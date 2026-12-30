//! Liberty-Factions: how hard each faction in a system looks for the player.
//!
//! Destroying a faction's ambient ships raises its heat in that system, and heat cools off once the killing stops.
//! A noticed player meets the faction's better ships, more often. A wanted player also meets its allies, and every
//! ship sent in response is hostile, whatever the player's standing with its faction. A hunted player meets three
//! wings at once, one of them aces who outrank the player.
//!
//! The game spawns ships by zone, each with a fixed level. This only changes who answers when a zone spawns ships.

use crate::GameRandom;
use crate::common::NicknameId;
use crate::common::ObjectId;
use crate::common::Reputation;
use crate::common::ReputationGroupId;
use crate::common::SystemId;
use crate::content::ControlledObject;
use crate::content::FactionReport;
use crate::content::Factions;
use crate::content::GameSupport;
use crate::content::Influence;
use crate::content::NpcShip;
use crate::content::NpcShipArchetype;
use crate::content::SpacePop;
use crate::content::VectorSet;
use crate::content::encounters::Encounter;
use crate::content::encounters::EncounterFormation;
use crate::content::meta_behaviors::MetaBehaviorType;
use crate::content::players::ContentPlayer;
use crate::content::players::PlayerShip;
use crate::content::systems::SystemInfo;
use crate::server::GameApi;
use crate::server::Reputations;
use liberty_platform::Settings;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

thread_local! {
    static HEAT: RefCell<BTreeMap<(SystemId, u32), HeatRecord>> = const { RefCell::new(BTreeMap::new()) };
    /// The classes diff1, diff2 and so on, which an encounter adds to its ships to give them their level.
    static LEVEL_CLASSES: Vec<u32> = (1..=Heat::LEVEL_CLASSES)
        .map(|level| NicknameId::create(Some(&format!("diff{level}"))))
        .collect();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeatLevel {
    Calm,
    Noticed,
    Wanted,
    Hunted,
}

/// The classes of a ship in a formation, without its level, and the highest level to send.
type ShipWish = (Rc<VectorSet<u32>>, i32);

/// The heat right after a kill, and when that was in game time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeatRecord {
    heat: f32,
    time: f64,
}

impl HeatRecord {
    fn heat_at(self, now: f64, quiet: f64, cooldown: f64) -> f32 {
        let cooling = (now - self.time - quiet).max(0.0);
        (self.heat - (cooling / cooldown) as f32).max(0.0)
    }
}

/// Ships of one faction that answer together.
pub struct HeatWing {
    pub faction: ReputationGroupId,
    /// One for each ship of the formation. None leaves the choice to the game.
    pub ships: Vec<Option<Rc<NpcShipArchetype>>>,
    pub hostile: bool,
    /// Picked to outrank the player.
    pub aces: bool,
}

impl HeatWing {
    /// Turns the ships against the player alone. Their faction's standing does not change.
    pub fn provoke(&self, ships: &[Rc<NpcShip>], player: &PlayerShip) {
        if !self.hostile || ships.is_empty() {
            return;
        }
        for ship in ships {
            Reputations::set_attitude(
                ship.required_reputation().get_reputation(),
                player.required_reputation().get_reputation(),
                Reputation::MIN_REPUTATION,
            );
        }
        if self.aces {
            FactionReport::event(format!(
                "Hunted: {} {} aces led by level {}",
                ships.len(),
                FactionReport::faction_name(self.faction),
                Heat::leader_level(&self.ships)
            ));
        }
    }
}

pub struct Heat;

impl Heat {
    /// Every kill adds 1.
    const NOTICED: f32 = 4.0;
    const WANTED: f32 = 10.0;
    const HUNTED: f32 = 16.0;
    pub const MAX: f32 = 20.0;
    /// How long after the last kill the heat starts to cool, unless `heat_quiet` is set.
    const QUIET_SECONDS: f64 = 180.0;
    /// How long one kill takes to cool off, unless `heat_cooldown` is set.
    const COOLDOWN_SECONDS: f64 = 120.0;
    /// How often an ally answers for a faction that wants the player.
    const ALLY_CHANCE: f32 = 0.5;
    /// How many wings hunt the player at once. The last are aces.
    const HUNTED_WINGS: usize = 3;
    /// The least ships that any zone may hold during a hunt.
    const HUNTED_CROWD: u32 = 12;
    /// How far aces are above the player's rating.
    const ACE_LEADER: i32 = 6;
    const ACE_WINGMAN: i32 = 3;
    const BOUNTY_HUNTERS: &str = "gd_bh_grp";
    /// The highest level of a fighter. Capital ships are above it.
    const TOP_LEVEL: i32 = 19;
    const LEVEL_CLASSES: i32 = 40;

    pub fn is_enabled() -> bool {
        Influence::is_enabled()
            && Settings::flag(Influence::SECTION, "heat", true)
            && GameApi::single_player()
    }
    pub fn clear() {
        HEAT.with(|heat| heat.borrow_mut().clear());
    }
    /// Raises the heat when a player destroyed an ambient ship.
    pub fn ship_killed(system: &SystemInfo, victim: ReputationGroupId, killer: ObjectId) {
        if !Self::is_enabled()
            || victim == ReputationGroupId::none()
            || ContentPlayer::find_by_ship(killer).is_none()
        {
            return;
        }
        Self::raise(system.get_id(), victim, 1.0);
    }
    /// Raises a faction's heat for something the player did to it.
    pub fn raise(id: SystemId, victim: ReputationGroupId, amount: f32) {
        if !Self::is_enabled() {
            return;
        }
        let before = Self::heat(id, victim);
        let heat = (before + amount).min(Self::MAX);
        HEAT.with(|records| {
            records.borrow_mut().insert(
                (id, victim.value),
                HeatRecord {
                    heat,
                    time: GameSupport::get_game_time(),
                },
            )
        });
        let level = Self::level_of(heat);
        if level > Self::level_of(before) {
            FactionReport::event(format!(
                "Heat {}: {} by {}",
                Influence::system_name(id),
                match level {
                    HeatLevel::Hunted => "hunted",
                    HeatLevel::Wanted => "wanted",
                    _ => "noticed",
                },
                FactionReport::faction_name(victim)
            ));
        }
    }
    pub fn heat(system: SystemId, faction: ReputationGroupId) -> f32 {
        let record = HEAT.with(|heat| heat.borrow().get(&(system, faction.value)).copied());
        record.map_or(0.0, |record| {
            record.heat_at(
                GameSupport::get_game_time(),
                Settings::number(Influence::SECTION, "heat_quiet", Self::QUIET_SECONDS),
                Self::cooldown(),
            )
        })
    }
    /// Every faction in the system that remembers the player, the hottest first.
    pub fn ranked(system: SystemId) -> Vec<(ReputationGroupId, f32)> {
        let factions: Vec<u32> = HEAT.with(|heat| {
            let heat = heat.borrow();
            heat.keys()
                .filter(|key| key.0 == system)
                .map(|key| key.1)
                .collect()
        });
        let mut ranked: Vec<_> = factions
            .into_iter()
            .map(ReputationGroupId::new)
            .map(|faction| (faction, Self::heat(system, faction)))
            .filter(|(_, heat)| *heat > 0.0)
            .collect();
        ranked.sort_by(|first, second| second.1.total_cmp(&first.1));
        ranked
    }
    pub fn level_of(heat: f32) -> HeatLevel {
        if heat >= Self::HUNTED {
            HeatLevel::Hunted
        } else if heat >= Self::WANTED {
            HeatLevel::Wanted
        } else if heat >= Self::NOTICED {
            HeatLevel::Noticed
        } else {
            HeatLevel::Calm
        }
    }
    /// How many times faster and likelier an encounter comes, by the hottest faction that can fly it. 1 when calm.
    pub fn urgency(system: SystemId, encounter: &Encounter) -> f32 {
        match Self::hottest(system, encounter) {
            HeatLevel::Calm => 1.0,
            HeatLevel::Noticed => 2.0,
            HeatLevel::Wanted | HeatLevel::Hunted => 3.0,
        }
    }
    fn hottest(system: SystemId, encounter: &Encounter) -> HeatLevel {
        if !Self::is_enabled() || HEAT.with(|heat| heat.borrow().is_empty()) {
            return HeatLevel::Calm;
        }
        let factions = encounter.factions.base.borrow();
        factions
            .iter()
            .map(|(faction, _)| Self::level_of(Self::heat(system, *faction)))
            .max()
            .unwrap_or(HeatLevel::Calm)
    }
    /// Picks the wings that answer for a formation's faction, or none when that is up to the game.
    pub fn respond(
        system: SystemId,
        level: i32,
        formation: &EncounterFormation,
        player: &PlayerShip,
    ) -> Vec<HeatWing> {
        if !Self::is_enabled() || !SpacePop::get_hostile_clamp() {
            return Vec::new();
        }
        let home = formation.faction.get();
        let heat = Self::heat(system, home);
        let heat_level = Self::level_of(heat);
        if heat_level == HeatLevel::Calm {
            return Vec::new();
        }
        let mut wanted = Vec::new();
        for ship in formation.ships.borrow().iter() {
            if ship.npc_ship_archetype.get().id != 0 {
                return Vec::new();
            }
            wanted.push((
                Self::without_level(&ship.classes),
                Self::target_level(level.max(1) + ship.difficulty.get(), heat),
            ));
        }
        let hostile = heat_level >= HeatLevel::Wanted;
        let hunted =
            heat_level == HeatLevel::Hunted && formation.behavior.get() != MetaBehaviorType::Trade;
        let count = if hunted { Self::HUNTED_WINGS } else { 1 };
        let mut wings = Vec::new();
        for index in 0..count {
            let aces = hunted && index == count - 1;
            let (faction, ships) = if aces {
                Self::find_aces(system, home, &wanted, player)
            } else {
                let own = Self::pick_ships(home, &wanted);
                (hostile && GameRandom::chance(Self::ALLY_CHANCE))
                    .then(|| Self::find_ally(system, home, &wanted, &own))
                    .flatten()
                    .unwrap_or((home, own))
            };
            wings.push(HeatWing {
                faction,
                ships,
                hostile,
                aces,
            });
        }
        wings
    }
    /// The most hostile ships that may fight the player at once, and the ships a zone may hold.
    pub fn crowd_limits(
        system: SystemId,
        encounter: &Encounter,
        battle: u32,
        zone: u32,
    ) -> (u32, u32) {
        if Self::hottest(system, encounter) == HeatLevel::Hunted {
            (
                battle.saturating_mul(Self::HUNTED_WINGS as u32),
                zone.max(Self::HUNTED_CROWD),
            )
        } else {
            (battle, zone)
        }
    }
    /// The friendly factions in the system, the one with the most influence first.
    fn friends(
        system: SystemId,
        home: ReputationGroupId,
    ) -> impl Iterator<Item = ReputationGroupId> {
        Influence::ranked(system)
            .into_iter()
            .map(|(faction, _)| faction)
            .filter(move |faction| {
                *faction != home
                    && Self::feelings(*faction, home) >= Reputation::FRIENDLY_REPUTATION
                    && !Self::is_company(&Influence::faction_name(*faction))
            })
    }
    fn feelings(faction: ReputationGroupId, other: ReputationGroupId) -> f32 {
        let mut feelings = 0.0f32;
        Reputations::get_reputation_group_other_feelings(faction, other, &mut feelings);
        feelings
    }
    /// The first friend that can send stronger ships than the faction's own.
    fn find_ally(
        system: SystemId,
        home: ReputationGroupId,
        wanted: &[ShipWish],
        own: &[Option<Rc<NpcShipArchetype>>],
    ) -> Option<(ReputationGroupId, Vec<Option<Rc<NpcShipArchetype>>>)> {
        let strongest = Self::leader_level(own);
        Self::friends(system, home)
            .map(|faction| (faction, Self::pick_ships(faction, wanted)))
            .find(|(_, ships)| {
                ships.iter().all(Option::is_some) && Self::leader_level(ships) > strongest
            })
    }
    /// The strongest pilots that the faction, its friends, or bounty hunters it can hire will send at a level above
    /// the player's.
    fn find_aces(
        system: SystemId,
        home: ReputationGroupId,
        wanted: &[ShipWish],
        player: &PlayerShip,
    ) -> (ReputationGroupId, Vec<Option<Rc<NpcShipArchetype>>>) {
        let mut strength = 0.0f32;
        Reputations::get_rank(player.required_reputation().get_reputation(), &mut strength);
        let wanted: Vec<ShipWish> = wanted
            .iter()
            .enumerate()
            .map(|(index, (classes, level))| {
                (
                    classes.clone(),
                    Self::ace_level(strength, index == 0).max(*level),
                )
            })
            .collect();
        let mut hunters = ReputationGroupId::none();
        Reputations::get_reputation_group(&mut hunters, Some(Self::BOUNTY_HUNTERS));
        let hired = (hunters != ReputationGroupId::none()
            && hunters != home
            && Self::feelings(hunters, home) >= Reputation::NEUTRAL_REPUTATION)
            .then_some(hunters);
        let mut best = (home, Self::pick_ships(home, &wanted));
        for faction in Self::friends(system, home).chain(hired) {
            let ships = Self::pick_ships(faction, &wanted);
            if ships.iter().all(Option::is_some)
                && Self::leader_level(&ships) > Self::leader_level(&best.1)
            {
                best = (faction, ships);
            }
        }
        best
    }
    fn ace_level(strength: f32, leader: bool) -> i32 {
        let above = if leader {
            Self::ACE_LEADER
        } else {
            Self::ACE_WINGMAN
        };
        (strength as i32 + above).min(Self::TOP_LEVEL)
    }
    /// Companies fly escorts, but do not fight for others.
    fn is_company(nickname: &str) -> bool {
        nickname.starts_with("co_")
    }
    fn leader_level(ships: &[Option<Rc<NpcShipArchetype>>]) -> i32 {
        ships
            .first()
            .and_then(Option::as_ref)
            .map_or(0, |ship| ship.get_level())
    }
    fn pick_ships(
        faction: ReputationGroupId,
        wanted: &[ShipWish],
    ) -> Vec<Option<Rc<NpcShipArchetype>>> {
        wanted
            .iter()
            .map(|(classes, level)| {
                let mut ships = Vec::new();
                Factions::find_npc_ship_archetypes(faction, classes, &mut ships);
                let best = Self::best_level(ships.iter().map(|ship| ship.get_level()), *level)?;
                ships.retain(|ship| ship.get_level() == best);
                Some(ships[GameRandom::element_index(&ships) as usize].clone())
            })
            .collect()
    }
    fn best_level(levels: impl Iterator<Item = i32>, target: i32) -> Option<i32> {
        levels.filter(|level| *level <= target).max()
    }
    fn without_level(classes: &VectorSet<u32>) -> Rc<VectorSet<u32>> {
        let kept = VectorSet::new();
        LEVEL_CLASSES.with(|levels| {
            for class in classes.base.borrow().iter() {
                if !levels.contains(class) {
                    kept.add_unique(class);
                }
            }
        });
        kept
    }
    /// The level of ship that a zone of this level sends at this heat.
    fn target_level(zone_level: i32, heat: f32) -> i32 {
        let raise = match Self::level_of(heat) {
            HeatLevel::Calm => return zone_level,
            HeatLevel::Noticed => 2.0 + (heat - Self::NOTICED) * 0.5,
            HeatLevel::Wanted | HeatLevel::Hunted => 6.0 + (heat - Self::WANTED) * 0.5,
        };
        (zone_level + raise as i32).min(Self::TOP_LEVEL.max(zone_level))
    }
    fn cooldown() -> f64 {
        Settings::number(Influence::SECTION, "heat_cooldown", Self::COOLDOWN_SECONDS).max(0.001)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_waits_then_cools() {
        let record = HeatRecord {
            heat: 10.0,
            time: 100.0,
        };
        assert_eq!(record.heat_at(100.0, 60.0, 45.0), 10.0);
        assert_eq!(record.heat_at(160.0, 60.0, 45.0), 10.0);
        assert_eq!(record.heat_at(205.0, 60.0, 45.0), 9.0);
        assert_eq!(record.heat_at(5000.0, 60.0, 45.0), 0.0);
    }
    #[test]
    fn levels_start_at_their_kills() {
        assert_eq!(Heat::level_of(3.9), HeatLevel::Calm);
        assert_eq!(Heat::level_of(4.0), HeatLevel::Noticed);
        assert_eq!(Heat::level_of(10.0), HeatLevel::Wanted);
        assert_eq!(Heat::level_of(16.0), HeatLevel::Hunted);
    }
    #[test]
    fn heat_raises_the_level_of_a_zone() {
        assert_eq!(Heat::target_level(1, 3.0), 1);
        assert_eq!(Heat::target_level(1, 4.0), 3);
        assert_eq!(Heat::target_level(1, 9.0), 5);
        assert_eq!(Heat::target_level(1, 10.0), 7);
        assert_eq!(Heat::target_level(1, Heat::MAX), 12);
        assert_eq!(Heat::target_level(17, Heat::MAX), 19);
        assert_eq!(Heat::target_level(22, Heat::MAX), 22);
    }
    #[test]
    fn a_hunt_outlasts_a_pause() {
        let record = HeatRecord {
            heat: Heat::MAX,
            time: 0.0,
        };
        let after = |minutes: f64| {
            Heat::level_of(record.heat_at(
                minutes * 60.0,
                Heat::QUIET_SECONDS,
                Heat::COOLDOWN_SECONDS,
            ))
        };
        assert_eq!(after(10.0), HeatLevel::Hunted);
        assert_eq!(after(20.0), HeatLevel::Wanted);
        assert_eq!(after(30.0), HeatLevel::Noticed);
        assert_eq!(after(40.0), HeatLevel::Calm);
    }
    #[test]
    fn aces_outrank_the_player() {
        assert_eq!(Heat::ace_level(9.0, true), 15);
        assert_eq!(Heat::ace_level(9.0, false), 12);
        assert_eq!(Heat::ace_level(30.0, true), 19);
    }
    #[test]
    fn companies_are_no_allies() {
        assert!(Heat::is_company("co_shi_grp"));
        assert!(!Heat::is_company("li_n_grp"));
    }
    #[test]
    fn a_faction_sends_its_best_ship_within_the_level() {
        let police = [2, 3, 4];
        assert_eq!(Heat::best_level(police.into_iter(), 3), Some(3));
        assert_eq!(Heat::best_level(police.into_iter(), 10), Some(4));
        assert_eq!(Heat::best_level(police.into_iter(), 1), None);
    }
}
