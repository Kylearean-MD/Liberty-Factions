//! Liberty-Factions: the space around a faction's bases, and what happens to those who are not welcome there.
//!
//! An unwelcome player is warned and has time to dock or leave. Staying costs reputation and raises heat.

use crate::common::BaseId;
use crate::common::NicknameId;
use crate::common::ObjectId;
use crate::common::ReputationGroupId;
use crate::common::SystemId;
use crate::common::Universe;
use crate::content::ControlledObject;
use crate::content::FactionHail;
use crate::content::FactionReport;
use crate::content::Heat;
use crate::content::Influence;
use crate::content::NpcDirectives;
use crate::content::ReportTone;
use crate::content::Standing;
use crate::content::players::ContentPlayer;
use crate::content::tolls::feelings_of;
use crate::content::tolls::lower_feelings;
use crate::content::tolls::owner_of;
use crate::server::GameApi;
use crate::server::space::SpaceObjects;
use glam::{Mat3, Vec3};
use liberty_platform::Settings;
use std::cell::RefCell;

thread_local! {
    static PATROL: RefCell<Patrol> = const { RefCell::new(Patrol::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trespass {
    Nothing,
    Warning,
    Offense,
}

/// Whose space the player is in.
#[derive(Clone, Copy)]
struct Host {
    base: ObjectId,
    owner: ReputationGroupId,
    standing: Standing,
}

/// The player's time in one faction's space.
#[derive(Clone, Copy)]
struct Visit {
    owner: ReputationGroupId,
    inside: f32,
    away: f32,
    /// The time inside at which the next offense counts. None before the warning.
    next_offense: Option<f32>,
}

impl Visit {
    fn new(owner: ReputationGroupId) -> Self {
        Self {
            owner,
            inside: 0.0,
            away: 0.0,
            next_offense: None,
        }
    }
    fn stay(&mut self, seconds: f32, grace: f32) -> Trespass {
        self.away = 0.0;
        self.inside += seconds;
        match self.next_offense {
            None => {
                self.next_offense = Some(self.inside + grace);
                Trespass::Warning
            }
            Some(next) if self.inside >= next => {
                self.next_offense = Some(self.inside + Territory::OFFENSE_SECONDS);
                Trespass::Offense
            }
            Some(_) => Trespass::Nothing,
        }
    }
    /// Whether the visit is over. A short hop outside does not start a new one.
    fn leave(&mut self, seconds: f32) -> bool {
        self.away += seconds;
        self.away >= Territory::FORGET_SECONDS
    }
}

struct Patrol {
    system: Option<SystemId>,
    bases: Vec<ObjectId>,
    visit: Option<Visit>,
    /// Seconds since the last look.
    waited: f32,
}

impl Patrol {
    const fn new() -> Self {
        Self {
            system: None,
            bases: Vec::new(),
            visit: None,
            waited: 0.0,
        }
    }
}

pub struct Territory;

impl Territory {
    /// How far a base's space reaches, unless `territory_km` is set.
    const KILOMETERS: f64 = 10.0;
    /// How long the player has to dock or leave, unless `trespass_grace` is set.
    const GRACE_SECONDS: f64 = 120.0;
    const OFFENSE_SECONDS: f32 = 60.0;
    const OFFENSE_FEELINGS: f32 = 0.05;
    const OFFENSE_HEAT: f32 = 1.0;
    const FORGET_SECONDS: f32 = 180.0;
    const LOOK_SECONDS: f32 = 1.0;

    fn is_enabled() -> bool {
        Influence::is_enabled()
            && Settings::flag(Influence::SECTION, "territory", true)
            && GameApi::single_player()
    }
    pub fn clear() {
        PATROL.with(|patrol| *patrol.borrow_mut() = Patrol::new());
    }
    /// Call as game time passes.
    pub fn update(player: &ContentPlayer, seconds: f32) {
        if !Self::is_enabled() {
            return;
        }
        let elapsed = PATROL.with(|patrol| {
            let mut patrol = patrol.borrow_mut();
            patrol.waited += seconds;
            (patrol.waited >= Self::LOOK_SECONDS).then(|| std::mem::take(&mut patrol.waited))
        });
        let Some(elapsed) = elapsed else {
            return;
        };
        if player.get_ship().is_none() {
            // Docking is what the warning asks for.
            PATROL.with(|patrol| patrol.borrow_mut().visit = None);
            return;
        }
        let owner = Self::owner_here(player);
        let trespass = PATROL.with(|patrol| Self::visit(&mut patrol.borrow_mut(), owner, elapsed));
        match owner {
            Some(host) => Self::respond(player, host, trespass),
            None => FactionHail::leave_territory(),
        }
    }
    fn visit(patrol: &mut Patrol, host: Option<Host>, seconds: f32) -> Trespass {
        match host {
            Some(Host { owner, .. }) => {
                let grace =
                    Settings::number(Influence::SECTION, "trespass_grace", Self::GRACE_SECONDS)
                        as f32;
                if patrol.visit.is_none_or(|visit| visit.owner != owner) {
                    patrol.visit = Some(Visit::new(owner));
                }
                patrol
                    .visit
                    .as_mut()
                    .map_or(Trespass::Nothing, |visit| visit.stay(seconds, grace))
            }
            None => {
                if patrol
                    .visit
                    .as_mut()
                    .is_some_and(|visit| visit.leave(seconds))
                {
                    patrol.visit = None;
                }
                Trespass::Nothing
            }
        }
    }
    fn respond(player: &ContentPlayer, host: Host, trespass: Trespass) {
        let Host {
            owner, standing, ..
        } = host;
        let name = FactionReport::faction_name(owner);
        if let (Some(hail), Some(ship)) = (hail_for(trespass, standing), player.get_ship()) {
            hail.send(owner, host.base, ship.get_id());
        }
        match (trespass, standing) {
            (Trespass::Nothing, _) => {}
            (Trespass::Warning, Standing::Hostile) => FactionReport::notice(
                format!("{name} space: you will be shot on sight"),
                ReportTone::Hostile,
            ),
            (Trespass::Warning, _) => FactionReport::notice(
                format!("{name} space: you are not welcome. Dock or leave"),
                ReportTone::Fleeing,
            ),
            // They are shooting already.
            (Trespass::Offense, Standing::Hostile) => {}
            (Trespass::Offense, _) => {
                lower_feelings(player, owner, Self::OFFENSE_FEELINGS);
                Heat::raise(player.get_system_id(), owner, Self::OFFENSE_HEAT);
                FactionReport::notice(
                    format!("{name}: trespassing. Your standing has dropped"),
                    ReportTone::Hostile,
                );
            }
        }
    }
    /// The faction whose space the player is in, when the player is not welcome in it.
    fn owner_here(player: &ContentPlayer) -> Option<Host> {
        let ship = player.get_ship()?;
        if ship.in_trade_lane() || !NicknameId::is_null(player.mission.get()) {
            return None;
        }
        let system = player.get_system_id();
        let reach =
            Settings::number(Influence::SECTION, "territory_km", Self::KILOMETERS) as f32 * 1000.0;
        let position = player.get_position();
        let (base, _) = Self::bases(system)
            .into_iter()
            .filter_map(|base| Some((base, position_of(base)?.distance(position))))
            .filter(|(_, distance)| *distance <= reach)
            .min_by(|first, second| first.1.total_cmp(&second.1))?;
        let owner = owner_of(base)?;
        let standing = Standing::of(feelings_of(player, owner), false);
        (standing <= Standing::Unwelcome).then_some(Host {
            base,
            owner,
            standing,
        })
    }
    /// The space objects of the bases in a system.
    fn bases(system: SystemId) -> Vec<ObjectId> {
        let known = PATROL.with(|patrol| {
            let patrol = patrol.borrow();
            (patrol.system == Some(system)).then(|| patrol.bases.clone())
        });
        if let Some(bases) = known {
            return bases;
        }
        let mut bases = Vec::new();
        let mut next = Universe::get_first_base();
        while let Some(base) = next {
            if base.get_system() == system
                && base.get_id() != BaseId::none()
                && base.get_space_object().is_valid()
            {
                bases.push(base.get_space_object());
            }
            next = Universe::get_next_base();
        }
        PATROL.with(|patrol| {
            let mut patrol = patrol.borrow_mut();
            patrol.system = Some(system);
            patrol.bases = bases.clone();
            patrol.visit = None;
        });
        bases
    }
}

fn hail_for(trespass: Trespass, standing: Standing) -> Option<FactionHail> {
    match (trespass, standing) {
        (Trespass::Warning, Standing::Hostile) => Some(FactionHail::Attack),
        (Trespass::Warning, _) => Some(FactionHail::KeepOut),
        (Trespass::Offense, Standing::Hostile) | (Trespass::Nothing, _) => None,
        (Trespass::Offense, _) => Some(FactionHail::Offended),
    }
}

fn position_of(object: ObjectId) -> Option<Vec3> {
    let mut position = Vec3::default();
    let mut orientation = Mat3::default();
    SpaceObjects::get_location_orientation(object, &mut position, &mut orientation)
        .then_some(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JUNKERS: ReputationGroupId = ReputationGroupId { value: 1 };
    const POLICE: ReputationGroupId = ReputationGroupId { value: 2 };

    fn host(owner: ReputationGroupId) -> Host {
        Host {
            base: ObjectId::none(),
            owner,
            standing: Standing::Unwelcome,
        }
    }

    #[test]
    fn a_warning_comes_before_any_offense() {
        let mut visit = Visit::new(JUNKERS);
        assert_eq!(visit.stay(1.0, 120.0), Trespass::Warning);
        for _ in 0..119 {
            assert_eq!(visit.stay(1.0, 120.0), Trespass::Nothing);
        }
        assert_eq!(visit.stay(1.0, 120.0), Trespass::Offense);
        for _ in 0..59 {
            assert_eq!(visit.stay(1.0, 120.0), Trespass::Nothing);
        }
        assert_eq!(visit.stay(1.0, 120.0), Trespass::Offense);
    }
    #[test]
    fn a_hop_outside_does_not_reset_the_clock() {
        let mut patrol = Patrol::new();
        let here = Some(host(JUNKERS));
        assert_eq!(Territory::visit(&mut patrol, here, 1.0), Trespass::Warning);
        Territory::visit(&mut patrol, None, 100.0);
        assert_eq!(Territory::visit(&mut patrol, here, 1.0), Trespass::Nothing);
        Territory::visit(&mut patrol, None, 180.0);
        assert_eq!(Territory::visit(&mut patrol, here, 1.0), Trespass::Warning);
    }
    #[test]
    fn each_faction_warns_for_itself() {
        let mut patrol = Patrol::new();
        for owner in [JUNKERS, POLICE] {
            let here = Some(host(owner));
            assert_eq!(Territory::visit(&mut patrol, here, 1.0), Trespass::Warning);
        }
    }
}
