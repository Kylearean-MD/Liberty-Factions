//! Liberty-Factions: what the owner of a trade lane asks of the player.

use crate::GameRandom;
use crate::common::NicknameId;
use crate::common::ObjectId;
use crate::common::Reputation;
use crate::common::ReputationGroupId;
use crate::content::ControlledObject;
use crate::content::FactionHail;
use crate::content::FactionReport;
use crate::content::GameSupport;
use crate::content::Influence;
use crate::content::ReportTone;
use crate::content::ReputationInstance;
use crate::content::Standing;
use crate::content::TollEvent;
use crate::content::TradeLane;
use crate::content::players::ContentPlayer;
use crate::content::systems::SystemInfo;
use crate::server::GameApi;
use crate::server::Reputations;
use crate::server::players::Player;
use crate::server::space::SpaceObjects;
use liberty_platform::Settings;
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::rc::Rc;

thread_local! {
    /// The lane that was last paid for, by its first ring, and when.
    static TICKET: Cell<Option<(ObjectId, f64)>> = const { Cell::new(None) };
    /// What each owner has said to the player since the game was loaded.
    static HEARD: RefCell<BTreeSet<(ReputationGroupId, TollEvent)>> = const { RefCell::new(BTreeSet::new()) };
}

pub struct Tolls;

impl Tolls {
    /// Credits for each kilometer, unless `toll_rate` is set.
    const RATE: f64 = 3.0;
    /// How long a toll covers its lane, so that nobody pays twice when pirates stop the ride.
    const TICKET_SECONDS: f64 = 600.0;
    /// The reputation that each ride on credit costs.
    const CREDIT_FEELINGS: f32 = 0.01;
    /// How often a toll is also spoken after the first time, unless `toll_voice_chance` is set.
    const VOICE_CHANCE: f64 = 0.33;

    fn is_enabled() -> bool {
        Influence::is_enabled()
            && Settings::flag(Influence::SECTION, "tolls", true)
            && GameApi::single_player()
    }
    pub fn clear() {
        TICKET.with(|ticket| ticket.set(None));
        HEARD.with(|heard| heard.borrow_mut().clear());
    }
    /// Whether the owner lets the player into the lane at this ring.
    pub fn may_enter(player: &ContentPlayer, ring: ObjectId) -> bool {
        let Some(toll) = Self::toll_at(player, ring) else {
            return true;
        };
        if toll.price.is_some() {
            return true;
        }
        FactionReport::notice(
            format!(
                "{}: lane closed to hostiles",
                FactionReport::faction_name(toll.owner)
            ),
            ReportTone::Hostile,
        );
        Self::hail(player, TollEvent::Closed, toll.owner, ring);
        false
    }
    /// Takes the toll when the ride starts. A player who cannot pay it owes it, and the owner minds a little.
    pub fn enter(player: &ContentPlayer, ring: ObjectId) {
        let Some(toll) = Self::toll_at(player, ring) else {
            return;
        };
        let Some(price) = toll.price else {
            return;
        };
        TICKET.with(|ticket| ticket.set(Some((toll.lane, GameSupport::get_game_time()))));
        if price <= 0 {
            return;
        }
        let owner = FactionReport::faction_name(toll.owner);
        let Some(owed) = Self::charge(player, toll.owner, price) else {
            FactionReport::notice(
                format!("{owner}: toll of {price} credits paid"),
                ReportTone::Plain,
            );
            Self::hail(player, TollEvent::Paid, toll.owner, ring);
            return;
        };
        lower_feelings(player, toll.owner, Self::CREDIT_FEELINGS);
        Self::hail(player, TollEvent::Owed, toll.owner, ring);
        FactionReport::notice(
            format!(
                "{owner}: toll of {price} credits on credit, you owe {owed}. Your standing has dropped slightly"
            ),
            ReportTone::Fleeing,
        );
    }
    /// Takes the money, or adds it to what the player owes when there is not enough. Returns the debt then.
    pub(crate) fn charge(
        player: &ContentPlayer,
        faction: ReputationGroupId,
        price: i32,
    ) -> Option<i32> {
        if cash_of(player) >= price {
            player.adjust_cash(-price);
            return None;
        }
        let mut debts = player.stats.toll_debts.borrow_mut();
        let debt = debts.entry(faction).or_default();
        *debt = debt.saturating_add(price);
        Some(*debt)
    }
    /// Speaks to the player, but not every time: the first time, and now and then after that. A notice always tells
    /// what happened.
    fn hail(player: &ContentPlayer, event: TollEvent, owner: ReputationGroupId, sender: ObjectId) {
        let first = HEARD.with(|heard| heard.borrow_mut().insert((owner, event)));
        let chance = Settings::number(Influence::SECTION, "toll_voice_chance", Self::VOICE_CHANCE);
        if !first && !GameRandom::chance(chance as f32) {
            return;
        }
        if let Some(ship) = player.get_ship() {
            FactionHail::Toll(event).send(owner, sender, ship.get_id());
        }
    }
    /// Pays the debts that the player has the money for. Call as game time passes.
    pub fn collect(player: &ContentPlayer) {
        if player.stats.toll_debts.borrow().is_empty()
            || !Influence::is_enabled()
            || !GameApi::single_player()
            || player.get_ship().is_none()
            || !NicknameId::is_null(player.mission.get())
        {
            return;
        }
        let paid = Self::settle(&mut player.stats.toll_debts.borrow_mut(), cash_of(player));
        for (faction, debt) in paid {
            player.adjust_cash(-debt);
            Self::hail(player, TollEvent::Settled, faction, ObjectId::none());
            FactionReport::notice(
                format!(
                    "{}: debt of {debt} credits paid",
                    FactionReport::faction_name(faction)
                ),
                ReportTone::Plain,
            );
        }
    }
    /// Takes out the debts that the cash covers in full.
    fn settle(
        debts: &mut BTreeMap<ReputationGroupId, i32>,
        mut cash: i32,
    ) -> Vec<(ReputationGroupId, i32)> {
        let mut paid = Vec::new();
        debts.retain(|faction, debt| {
            if *debt > cash {
                return true;
            }
            cash -= *debt;
            paid.push((*faction, *debt));
            false
        });
        paid
    }
    /// What the player of a single player game owes a faction.
    pub fn debt_to(faction: ReputationGroupId) -> i32 {
        FactionReport::player()
            .and_then(|player| player.stats.toll_debts.borrow().get(&faction).copied())
            .unwrap_or_default()
    }
    /// None when nothing is owed: there is no owner, a mission is running, or the lane is paid for.
    fn toll_at(player: &ContentPlayer, ring: ObjectId) -> Option<Toll> {
        if !Self::is_enabled() || !NicknameId::is_null(player.mission.get()) {
            return None;
        }
        let owner = owner_of(ring)?;
        let mut lane: Option<Rc<TradeLane>> = None;
        let system: Rc<SystemInfo> = player.get_system()?;
        system.find_trade_lane(ring, &mut lane);
        let lane = lane?;
        let first = lane.rings.base.borrow().first()?.ring.get();
        let now = GameSupport::get_game_time();
        if TICKET
            .with(Cell::get)
            .is_some_and(|(paid, time)| paid == first && now - time < Self::TICKET_SECONDS)
        {
            return None;
        }
        let kilometers = lane.start.get().distance(lane.end.get()) / 1000.0;
        let rate = Settings::number(Influence::SECTION, "toll_rate", Self::RATE) as f32;
        Some(Toll {
            owner,
            lane: first,
            price: Self::price(standing_with(player, owner), kilometers * rate),
        })
    }
    /// The toll at a standing, from the normal one. None is refused.
    fn price(standing: Standing, normal: f32) -> Option<i32> {
        let normal = normal.max(0.0).round() as i32;
        match standing {
            Standing::Hostile => None,
            Standing::Unwelcome => Some(normal.saturating_mul(2)),
            Standing::Neutral => Some(normal),
            Standing::Partner | Standing::Member => Some(0),
        }
    }
}

struct Toll {
    owner: ReputationGroupId,
    lane: ObjectId,
    price: Option<i32>,
}

/// The faction that a station, planet or lane ring belongs to.
pub(crate) fn owner_of(object: ObjectId) -> Option<ReputationGroupId> {
    let mut vibe = -1;
    if !SpaceObjects::get_reputation(object, &mut vibe) {
        return None;
    }
    let mut owner = ReputationGroupId::none();
    Reputations::get_affiliation(vibe, &mut owner);
    (owner != ReputationGroupId::none()).then_some(owner)
}

fn cash_of(player: &ContentPlayer) -> i32 {
    let mut cash = 0;
    Player::inspect_cash(player.client, &mut cash);
    cash
}

/// Lowers what one faction thinks of the player. Its friends and enemies do not care.
pub(crate) fn lower_feelings(player: &ContentPlayer, faction: ReputationGroupId, by: f32) {
    let feelings = feelings_of(player, faction) - by;
    Reputations::set_reputation(
        player.get_reputation(),
        faction,
        feelings.max(Reputation::MIN_REPUTATION),
    );
}

pub(crate) fn feelings_of(player: &ContentPlayer, faction: ReputationGroupId) -> f32 {
    let mut feelings = 0.0f32;
    Reputations::get_reputation_group_feelings(player.get_reputation(), faction, &mut feelings);
    feelings
}

pub(crate) fn standing_with(player: &ContentPlayer, faction: ReputationGroupId) -> Standing {
    Standing::of(feelings_of(player, faction), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_ride_free_and_enemies_do_not_ride() {
        assert_eq!(Tolls::price(Standing::Hostile, 156.0), None);
        assert_eq!(Tolls::price(Standing::Unwelcome, 156.0), Some(312));
        assert_eq!(Tolls::price(Standing::Neutral, 155.7), Some(156));
        assert_eq!(Tolls::price(Standing::Partner, 156.0), Some(0));
        assert_eq!(Tolls::price(Standing::Member, 156.0), Some(0));
    }
    #[test]
    fn debts_are_paid_in_full_or_not_at_all() {
        let [small, large] = [1, 2].map(ReputationGroupId::new);
        let mut debts = BTreeMap::from([(small, 113), (large, 400)]);
        assert!(Tolls::settle(&mut debts, 112).is_empty());
        assert!(Tolls::settle(&mut debts, 500) == vec![(small, 113)]);
        assert!(Tolls::settle(&mut debts, 400) == vec![(large, 400)]);
        assert!(debts.is_empty());
    }
    #[test]
    fn a_bad_rate_is_no_income() {
        assert_eq!(Tolls::price(Standing::Neutral, -20.0), Some(0));
    }
}
