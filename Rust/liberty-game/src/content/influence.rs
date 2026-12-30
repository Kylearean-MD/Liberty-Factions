//! Liberty-Factions: how much of each star system every faction holds.
//!
//! Milestone 1 only measures. It works out each system's starting shares from its patrol zones, moves them when
//! an ambient ship is destroyed, and writes them to the log. Nothing in the game reads them yet.
//!
//! Turn it on with `enabled = true` under `[Factions]` in Liberty.ini, or with
//! `LIBERTY_SETTINGS=Factions.enabled=true`.

use crate::common::ObjectId;
use crate::common::ReputationGroupId;
use crate::common::SystemId;
use crate::common::Universe;
use crate::content::Attitude;
use crate::content::FactionHail;
use crate::content::FactionReport;
use crate::content::Factions;
use crate::content::GearScan;
use crate::content::Heat;
use crate::content::SystemZone;
use crate::content::Territory;
use crate::content::Tolls;
use crate::content::players::ContentPlayer;
use crate::content::systems::SystemInfo;
use liberty_platform::Log;
use liberty_platform::Settings;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

thread_local! {
    static SYSTEMS: RefCell<BTreeMap<SystemId, SystemInfluence>> = const { RefCell::new(BTreeMap::new()) };
}

/// The factions' shares of one system. They add up to 1, or there are none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemInfluence {
    shares: BTreeMap<u32, f32>,
}

impl SystemInfluence {
    pub fn from_weights(weights: impl IntoIterator<Item = (ReputationGroupId, f32)>) -> Self {
        let mut shares: BTreeMap<u32, f32> = BTreeMap::new();
        for (faction, weight) in weights {
            if weight.is_finite() && weight > 0.0 {
                *shares.entry(faction.value).or_default() += weight;
            }
        }
        let total: f32 = shares.values().sum();
        for share in shares.values_mut() {
            *share /= total;
        }
        Self { shares }
    }
    pub fn is_empty(&self) -> bool {
        self.shares.is_empty()
    }
    pub fn share(&self, faction: ReputationGroupId) -> f32 {
        self.shares.get(&faction.value).copied().unwrap_or(0.0)
    }
    /// Every faction and its share, the largest first.
    pub fn ranked(&self) -> Vec<(ReputationGroupId, f32)> {
        let mut ranked: Vec<_> = self
            .shares
            .iter()
            .map(|(&faction, &share)| (ReputationGroupId::new(faction), share))
            .collect();
        ranked.sort_by(|first, second| second.1.total_cmp(&first.1));
        ranked
    }
    /// Moves up to `amount` from one faction to others, split by their weights. Returns what moved: never more
    /// than the loser holds, and nothing when nobody can gain it.
    pub fn transfer(
        &mut self,
        loser: ReputationGroupId,
        gainers: &[(ReputationGroupId, f32)],
        amount: f32,
    ) -> f32 {
        let gainers: Vec<_> = gainers
            .iter()
            .filter(|(faction, weight)| *faction != loser && *weight > 0.0)
            .collect();
        let total: f32 = gainers.iter().map(|(_, weight)| weight).sum();
        let moved = amount.min(self.share(loser));
        if total <= 0.0 || moved <= 0.0 {
            return 0.0;
        }
        *self.shares.entry(loser.value).or_default() -= moved;
        for (faction, weight) in gainers {
            *self.shares.entry(faction.value).or_default() += moved * weight / total;
        }
        moved
    }
}

pub struct Influence;

impl Influence {
    pub const SECTION: &str = "Factions";
    /// The share of a system that one destroyed ship moves, unless `kill_share` is set.
    const KILL_SHARE: f64 = 0.001;
    const LOGGED_FACTIONS: usize = 6;

    pub fn is_enabled() -> bool {
        Settings::flag(Self::SECTION, "enabled", false)
    }
    pub fn clear() {
        SYSTEMS.with(|systems| systems.borrow_mut().clear());
        FactionReport::clear();
        Heat::clear();
        FactionHail::clear();
        Territory::clear();
        Tolls::clear();
        GearScan::clear();
    }
    /// Gives a system its starting shares when it is first entered. Its zones must be loaded.
    pub fn enter_system(system: &SystemInfo) {
        if !Self::is_enabled() {
            return;
        }
        let id = system.get_id();
        if SYSTEMS.with(|systems| systems.borrow().contains_key(&id)) {
            return;
        }
        let influence =
            SystemInfluence::from_weights(Self::zone_weights(&system.zone_list.borrow()));
        if influence.is_empty() {
            return;
        }
        Log::notice(&format!(
            "Influence {} start: {}",
            Self::system_name(id),
            Self::describe(&influence)
        ));
        SYSTEMS.with(|systems| systems.borrow_mut().insert(id, influence));
    }
    /// Moves influence away from the faction of an ambient ship that was destroyed. An NPC wins it for its own
    /// faction. A player wins it for the factions in the system that are hostile to the victim's.
    pub fn ship_killed(system: &SystemInfo, victim: ReputationGroupId, killer: ObjectId) {
        if !Self::is_enabled() || victim == ReputationGroupId::none() {
            return;
        }
        Self::enter_system(system);
        let id = system.get_id();
        let Some(mut influence) = SYSTEMS.with(|systems| systems.borrow().get(&id).cloned()) else {
            return;
        };
        let by_player = ContentPlayer::find_by_ship(killer).is_some();
        let gainers: Vec<(ReputationGroupId, f32)> = if by_player {
            influence
                .ranked()
                .into_iter()
                .filter(|(faction, _)| {
                    Factions::get_attitude(*faction, victim) == Attitude::Hostile
                })
                .collect()
        } else {
            system
                .find_ship(killer)
                .map(|ship| ship.get_affiliation())
                .filter(|faction| *faction != ReputationGroupId::none())
                .map(|faction| vec![(faction, 1.0)])
                .unwrap_or_default()
        };
        let amount = Settings::number(Self::SECTION, "kill_share", Self::KILL_SHARE) as f32;
        let moved = influence.transfer(victim, &gainers, amount);
        if moved <= 0.0 {
            return;
        }
        FactionReport::event(format!(
            "Influence {}: {} lost {:.2}% to {}",
            Self::system_name(id),
            FactionReport::faction_name(victim),
            moved * 100.0,
            if by_player {
                "the player".to_string()
            } else {
                FactionReport::faction_name(gainers[0].0)
            },
        ));
        Log::notice(&format!(
            "Influence {} now: {}",
            Self::system_name(id),
            Self::describe(&influence)
        ));
        SYSTEMS.with(|systems| systems.borrow_mut().insert(id, influence));
    }
    /// How often each faction is met: a zone counts by its density, an encounter by its weight in the zone, and a
    /// faction by its weight in the encounter.
    fn zone_weights(zones: &[Rc<SystemZone>]) -> Vec<(ReputationGroupId, f32)> {
        let mut weights = Vec::new();
        for zone in zones {
            let density = zone.population.density.get() as f32;
            let encounters = zone.population.encounters.base.borrow();
            let encounter_total: f32 = encounters.iter().map(|(_, weight)| weight).sum();
            if density <= 0.0 || encounter_total <= 0.0 {
                continue;
            }
            for (encounter, encounter_weight) in encounters.iter() {
                let factions = encounter.factions.base.borrow();
                let faction_total: f32 = factions.iter().map(|(_, weight)| weight).sum();
                if faction_total <= 0.0 {
                    continue;
                }
                for (faction, weight) in factions.iter() {
                    weights.push((
                        *faction,
                        density * encounter_weight / encounter_total * weight / faction_total,
                    ));
                }
            }
        }
        weights
    }
    fn describe(influence: &SystemInfluence) -> String {
        influence
            .ranked()
            .iter()
            .take(Self::LOGGED_FACTIONS)
            .map(|(faction, share)| {
                format!("{} {:.1}%", Self::faction_name(*faction), share * 100.0)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn faction_name(faction: ReputationGroupId) -> String {
        let mut nickname = String::new();
        crate::common::Reputation::get_nickname(&mut nickname, faction);
        nickname
    }
    /// Every faction in the system and its share, the largest first.
    pub fn ranked(system: SystemId) -> Vec<(ReputationGroupId, f32)> {
        SYSTEMS.with(|systems| {
            systems
                .borrow()
                .get(&system)
                .map(SystemInfluence::ranked)
                .unwrap_or_default()
        })
    }
    pub fn system_name(system: SystemId) -> String {
        Universe::get_system(system)
            .and_then(|system| system.get_nickname())
            .unwrap_or_else(|| system.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAVY: ReputationGroupId = ReputationGroupId { value: 1 };
    const ROGUES: ReputationGroupId = ReputationGroupId { value: 2 };
    const HUNTERS: ReputationGroupId = ReputationGroupId { value: 3 };

    fn system() -> SystemInfluence {
        SystemInfluence::from_weights([(NAVY, 4.0), (ROGUES, 3.0), (NAVY, 2.0), (HUNTERS, 1.0)])
    }
    fn total(influence: &SystemInfluence) -> f32 {
        influence.shares.values().sum()
    }
    fn close(first: f32, second: f32) -> bool {
        (first - second).abs() < 1e-5
    }

    #[test]
    fn weights_become_shares() {
        let influence = system();
        assert!(close(influence.share(NAVY), 0.6));
        assert!(close(influence.share(ROGUES), 0.3));
        assert!(close(total(&influence), 1.0));
        assert!(influence.ranked()[0].0 == NAVY);
    }
    #[test]
    fn useless_weights_leave_nothing() {
        let influence =
            SystemInfluence::from_weights([(NAVY, 0.0), (ROGUES, -1.0), (HUNTERS, f32::NAN)]);
        assert!(influence.is_empty());
    }
    #[test]
    fn a_kill_moves_share_by_weight() {
        let mut influence = system();
        let moved = influence.transfer(ROGUES, &[(NAVY, 3.0), (HUNTERS, 1.0)], 0.04);
        assert!(close(moved, 0.04));
        assert!(close(influence.share(ROGUES), 0.26));
        assert!(close(influence.share(NAVY), 0.63));
        assert!(close(influence.share(HUNTERS), 0.11));
        assert!(close(total(&influence), 1.0));
    }
    #[test]
    fn a_faction_cannot_lose_more_than_it_holds() {
        let mut influence = system();
        assert!(close(
            influence.transfer(HUNTERS, &[(ROGUES, 1.0)], 0.5),
            0.1
        ));
        assert_eq!(influence.share(HUNTERS), 0.0);
        assert_eq!(influence.transfer(HUNTERS, &[(ROGUES, 1.0)], 0.5), 0.0);
        assert!(close(total(&influence), 1.0));
    }
    #[test]
    fn nothing_moves_without_another_faction_to_gain() {
        let mut influence = system();
        assert_eq!(influence.transfer(NAVY, &[], 0.1), 0.0);
        assert_eq!(influence.transfer(NAVY, &[(NAVY, 1.0)], 0.1), 0.0);
        assert_eq!(influence, system());
    }
    #[test]
    fn a_newcomer_can_gain_share() {
        let mut influence = system();
        let newcomer = ReputationGroupId { value: 9 };
        influence.transfer(NAVY, &[(newcomer, 1.0)], 0.01);
        assert!(close(influence.share(newcomer), 0.01));
    }
}
