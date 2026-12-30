//! Liberty-Factions: a faction's pilots object to guns of theirs that they would not have sold to the player.
//!
//! The game already has patrols that scan ships for contraband. This looks at the same scan for the scanning
//! faction's own guns. Their shops ask for a standing, higher for better guns, and that is the permission.

use crate::GameRandom;
use crate::common::ArchetypeId;
use crate::common::BaseDataList;
use crate::common::EquipmentItemVector;
use crate::common::GoodId;
use crate::common::GoodList;
use crate::common::MarketGoodInfo;
use crate::common::NicknameId;
use crate::common::ObjectId;
use crate::common::Reputation;
use crate::common::ReputationGroupId;
use crate::common::StringId;
use crate::content::ControlledObject;
use crate::content::FactionHail;
use crate::content::FactionProfile;
use crate::content::FactionReport;
use crate::content::GameSupport;
use crate::content::Influence;
use crate::content::NpcShip;
use crate::content::Permits;
use crate::content::ReportTone;
use crate::content::Standing;
use crate::content::Tolls;
use crate::content::VoiceFlags;
use crate::content::VoiceProperties;
use crate::content::players::ContentPlayer;
use crate::content::tolls::feelings_of;
use crate::content::tolls::lower_feelings;
use crate::content::tolls::standing_with;
use crate::server::GameApi;
use crate::server::Reputations;
use crate::server::space::SpaceObjects;
use liberty_platform::Settings;
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

type GunList = Rc<BTreeMap<ArchetypeId, Gun>>;

thread_local! {
    static GUNS: RefCell<BTreeMap<ReputationGroupId, GunList>> = const { RefCell::new(BTreeMap::new()) };
    /// Seconds since the player came to space.
    static IN_SPACE: Cell<f32> = const { Cell::new(0.0) };
    /// When each faction last fined the player.
    static FINED: RefCell<BTreeMap<ReputationGroupId, f64>> = const { RefCell::new(BTreeMap::new()) };
}

/// One of a faction's own guns.
#[derive(Clone, Copy)]
struct Gun {
    name: StringId,
    price: f32,
    /// The standing that the shops ask for.
    needed: f32,
}

pub struct GearScan;

impl GearScan {
    /// The part of the guns' price that is the fine, unless `gear_fine` is set.
    const FINE: f64 = 0.25;
    const LOWEST_FINE: i32 = 100;
    const FEELINGS: f32 = 0.03;
    /// How long one fine keeps the faction's other patrols quiet.
    const TRUCE_SECONDS: f64 = 600.0;
    /// How much more often those who are unwelcome are scanned.
    const UNWELCOME_CHANCE: f32 = 2.0;
    /// How much further away the scan may happen than its announcement.
    const REACH: f32 = 2.0;
    /// When a pilot gives up who has announced a scan.
    const PATIENCE_SECONDS: f32 = 30.0;
    /// How long patrols leave a player alone who has just come to space.
    const LAUNCH_SECONDS: f32 = 30.0;

    fn is_enabled() -> bool {
        Influence::is_enabled()
            && Settings::flag(Influence::SECTION, "gear_scans", true)
            && GameApi::single_player()
    }
    pub fn clear() {
        GUNS.with(|guns| guns.borrow_mut().clear());
        FINED.with(|fined| fined.borrow_mut().clear());
    }
    /// Call as game time passes.
    pub fn update(player: &ContentPlayer, seconds: f32) {
        IN_SPACE.set(if player.get_ship().is_some() {
            IN_SPACE.get() + seconds
        } else {
            0.0
        });
    }
    pub fn has_just_launched(ship: ObjectId) -> bool {
        IN_SPACE.get() < Self::LAUNCH_SECONDS
            && Self::is_enabled()
            && ContentPlayer::find_by_ship(ship).is_some()
    }
    /// Pirates scan without a word. The player hears it from them all, so that no fine comes out of nowhere.
    pub fn warns(patrol: &NpcShip, ship: ObjectId) -> bool {
        let mut voice = 0;
        SpaceObjects::get_voice_id(patrol.get_id(), &mut voice);
        Self::is_enabled()
            && ContentPlayer::find_by_ship(ship).is_some()
            && VoiceProperties::find_voice(voice).is_some_and(|voice| voice.has(VoiceFlags::Scan))
    }
    /// Writes in the chat that a scan begins, in case the pilot is not heard.
    pub fn tell(patrol: &NpcShip, ship: ObjectId) {
        Self::tell_about(patrol, ship, "a patrol is scanning your ship");
    }
    fn tell_about(patrol: &NpcShip, ship: ObjectId, text: &str) -> bool {
        let told = Self::is_enabled() && ContentPlayer::find_by_ship(ship).is_some();
        if told {
            FactionReport::notice(
                format!(
                    "{}: {text}",
                    FactionReport::faction_name(patrol.get_affiliation())
                ),
                ReportTone::Plain,
            );
        }
        told
    }
    pub fn tell_clean(patrol: &NpcShip, ship: ObjectId) {
        Self::tell_about(patrol, ship, "scan done, you may go");
    }
    /// Returns whether it was the player's ship.
    pub fn tell_broken_off(patrol: &NpcShip, ship: ObjectId) -> bool {
        Self::tell_about(patrol, ship, "the patrol broke off its scan")
    }
    /// Pilots follow at the very distance that they scan from, and drift out of it while they speak. Their scanners
    /// reach much further.
    pub fn reach(ship: ObjectId, usual: f32) -> f32 {
        if Self::is_enabled() && ContentPlayer::find_by_ship(ship).is_some() {
            usual * Self::REACH
        } else {
            usual
        }
    }
    pub fn is_too_slow(ship: ObjectId, seconds: f32) -> bool {
        seconds > Self::PATIENCE_SECONDS
            && Self::is_enabled()
            && ContentPlayer::find_by_ship(ship).is_some()
    }
    /// Writes in the chat which cargo a patrol wants.
    pub fn tell_demand(patrol: &NpcShip, ship: ObjectId, good: GoodId) {
        if !Self::is_enabled() || ContentPlayer::find_by_ship(ship).is_none() {
            return;
        }
        let good = GoodList::find_by_id(good)
            .and_then(|good| FactionReport::text(good.ids_name.get()))
            .unwrap_or_else(|| "cargo".to_string());
        FactionReport::notice(
            format!(
                "{}: drop your {good}, or they will attack",
                FactionReport::faction_name(patrol.get_affiliation())
            ),
            ReportTone::Hostile,
        );
    }
    /// How likely a patrol is to scan a ship that it meets.
    pub fn is_scanned(patrol: &NpcShip, ship: ObjectId, usual: f32) -> bool {
        let player = ContentPlayer::find_by_ship(ship).filter(|_| Self::is_enabled());
        let chance = player.map_or(usual, |player| {
            let set = Settings::number(Influence::SECTION, "scan_chance", -1.0) as f32;
            if set >= 0.0 {
                set
            } else if standing_with(&player, patrol.get_affiliation()) == Standing::Unwelcome {
                usual * Self::UNWELCOME_CHANCE
            } else {
                usual
            }
        });
        GameRandom::chance(chance)
    }
    /// Looks at what a scan found. True when the patrol fined the player, and so has no other comment.
    pub fn inspect(
        patrol: &NpcShip,
        ship: ObjectId,
        found: &EquipmentItemVector,
        speaks: bool,
    ) -> bool {
        let Some(player) = ContentPlayer::find_by_ship(ship).filter(|_| Self::is_enabled()) else {
            return false;
        };
        if !NicknameId::is_null(player.mission.get()) {
            return false;
        }
        let faction = patrol.get_affiliation();
        if Permits::is_held(&player, faction) {
            return false;
        }
        let feelings = feelings_of(&player, faction);
        let guns = Self::guns_of(faction);
        let offenses: Vec<Gun> = found
            .equip
            .borrow()
            .iter()
            .filter_map(|item| guns.get(&item.get_archetype_id()))
            .filter(|gun| gun.needed > feelings)
            .copied()
            .collect();
        let Some(worst) = offenses
            .iter()
            .max_by(|first, second| first.needed.total_cmp(&second.needed))
        else {
            return false;
        };
        let now = GameSupport::get_game_time();
        let fined = FINED.with(|fined| fined.borrow().get(&faction).copied());
        if let Some(minutes) = fined.and_then(|time| Self::truce_minutes(now - time)) {
            FactionReport::notice(
                format!(
                    "{}: already fined for your guns. They let it pass for {minutes} more min",
                    FactionReport::faction_name(faction)
                ),
                ReportTone::Plain,
            );
            return false;
        }
        FINED.with(|fined| fined.borrow_mut().insert(faction, now));
        let hail = Self::punish(&player, faction, &offenses, worst);
        if speaks && let Some(ship) = player.get_ship() {
            hail.send(faction, patrol.get_id(), ship.get_id());
        }
        true
    }
    /// What is left of the truce, in minutes that have begun. None when it is over.
    fn truce_minutes(seconds_since_fine: f64) -> Option<i32> {
        let left = Self::TRUCE_SECONDS - seconds_since_fine;
        (left > 0.0).then(|| (left / 60.0).ceil() as i32)
    }
    /// Takes the fine. Returns what the pilot has to say about it.
    fn punish(
        player: &ContentPlayer,
        faction: ReputationGroupId,
        offenses: &[Gun],
        worst: &Gun,
    ) -> FactionHail {
        let rate = Settings::number(Influence::SECTION, "gear_fine", Self::FINE);
        let fine = Self::fine(offenses.iter().map(|gun| gun.price), rate);
        let name = FactionReport::faction_name(faction);
        let gun = FactionReport::text(worst.name).unwrap_or_else(|| "gun".to_string());
        FactionReport::notice(
            format!(
                "{name}: your {gun} needs a standing of {:+.2} with us, and yours is {:+.2}",
                worst.needed,
                feelings_of(player, faction)
            ),
            ReportTone::Hostile,
        );
        lower_feelings(player, faction, Self::FEELINGS);
        let (payment, hail) = match Tolls::charge(player, faction, fine) {
            None => (
                format!("{name}: fine of {fine} credits paid. Your standing has dropped"),
                FactionHail::FinePaid,
            ),
            Some(owed) => (
                format!(
                    "{name}: fine of {fine} credits, you owe {owed}. Your standing has dropped"
                ),
                FactionHail::FineOwed,
            ),
        };
        FactionReport::notice(payment, ReportTone::Fleeing);
        hail
    }
    fn fine(prices: impl Iterator<Item = f32>, rate: f64) -> i32 {
        let fine = prices.map(f64::from).sum::<f64>() * rate.max(0.0);
        (fine.round() as i32).max(Self::LOWEST_FINE)
    }
    /// The faction whose own gun it is, the standing that it asks for, and the player's.
    pub fn owner_of_gun(gun: ArchetypeId) -> Option<(ReputationGroupId, f32, f32)> {
        if !Self::is_enabled() {
            return None;
        }
        let player = FactionReport::player()?;
        // The Order has guns but no profile, because it belongs to the story.
        let mut makers = FactionProfile::nicknames();
        makers.push("fc_or_grp".to_string());
        makers.iter().find_map(|nickname| {
            let mut faction = ReputationGroupId::none();
            Reputations::get_reputation_group(&mut faction, Some(nickname));
            let needed = Self::guns_of(faction).get(&gun)?.needed;
            Some((faction, needed, feelings_of(&player, faction)))
        })
    }
    /// The Order belongs to the story, and deals with nobody.
    pub fn has_own_guns(faction: ReputationGroupId) -> bool {
        Influence::faction_name(faction) != "fc_or_grp" && !Self::guns_of(faction).is_empty()
    }
    fn guns_of(faction: ReputationGroupId) -> GunList {
        if let Some(guns) = GUNS.with(|guns| guns.borrow().get(&faction).cloned()) {
            return guns;
        }
        let guns: GunList = Rc::new(
            gun_names(&Influence::faction_name(faction))
                .iter()
                .filter_map(|name| {
                    let good = GoodList::find_by_nickname(Some(name))?;
                    let gun = Gun {
                        name: good.ids_name.get(),
                        price: good.price.get(),
                        needed: needed_standing(good.good_id.get()),
                    };
                    Some((good.archetype_id.get(), gun))
                })
                .collect(),
        );
        GUNS.with(|all| all.borrow_mut().insert(faction, guns.clone()));
        guns
    }
}

/// The names that the game gives a faction's own guns, whether they exist or not. The houses' guns are sold
/// everywhere, so they have none.
fn gun_names(faction: &str) -> Vec<String> {
    let faction = faction.to_ascii_lowercase();
    let Some(owner) = faction
        .strip_suffix("_grp")
        .filter(|owner| owner.starts_with("fc_") || owner.starts_with("gd_"))
    else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for kind in ["gun01", "gun02", "turret01", "turret02"] {
        names.extend((1..=6).map(|mark| format!("{owner}_{kind}_mark{mark:02}")));
    }
    names
}

/// The lowest standing that any shop sells it for. What no shop sells is for partners.
fn needed_standing(good: GoodId) -> f32 {
    BaseDataList::required()
        .bases
        .borrow()
        .iter()
        .filter_map(|base| base.market.borrow().get(&good).cloned())
        .filter(MarketGoodInfo::is_sold_by_base)
        .map(|terms| terms.required_reputation.get())
        .min_by(f32::total_cmp)
        .unwrap_or(Reputation::FRIENDLY_REPUTATION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factions_have_guns_of_their_own_and_houses_do_not() {
        let names = gun_names("FC_J_grp");
        assert!(names.contains(&"fc_j_gun01_mark02".to_string()));
        assert!(names.contains(&"fc_j_turret01_mark03".to_string()));
        assert!(gun_names("li_p_grp").is_empty());
        assert!(gun_names("co_be_grp").is_empty());
    }
    #[test]
    fn a_fine_buys_ten_minutes() {
        assert_eq!(GearScan::truce_minutes(1.0), Some(10));
        assert_eq!(GearScan::truce_minutes(590.0), Some(1));
        assert_eq!(GearScan::truce_minutes(600.0), None);
    }
    #[test]
    fn a_fine_is_part_of_the_price() {
        assert_eq!(GearScan::fine([2000.0, 1000.0].into_iter(), 0.25), 750);
        assert_eq!(GearScan::fine([40.0].into_iter(), 0.25), 100);
        assert_eq!(GearScan::fine([4000.0].into_iter(), -1.0), 100);
    }
}
