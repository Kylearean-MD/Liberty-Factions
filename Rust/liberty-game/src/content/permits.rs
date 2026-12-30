//! Liberty-Factions: a permit gives a neutral player what partners have, for a while. The faction's people sell it
//! in bars, where they also sell introductions.

use crate::common::FormattedArgumentType;
use crate::common::FormattedText;
use crate::common::NicknameId;
use crate::common::ObjectId;
use crate::common::ReputationGroupId;
use crate::common::StringId;
use crate::content::BribeOffer;
use crate::content::FactionReport;
use crate::content::GearScan;
use crate::content::Influence;
use crate::content::ReportTone;
use crate::content::Standing;
use crate::content::TraderCargo;
use crate::content::players::ContentPlayer;
use crate::content::random_missions::FactionLegality;
use crate::content::random_missions::FactionProperties;
use crate::content::tolls::feelings_of;
use crate::content::tolls::standing_with;
use crate::server::GameApi;
use liberty_platform::Settings;
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    static WAS_IN_SPACE: Cell<bool> = const { Cell::new(false) };
}

pub struct Permits;

impl Permits {
    /// Stands for the offer's words, which are not among the game's own texts.
    pub const OFFER_TEXT: StringId = StringId(0xFAC7_0001);
    /// The price at a standing of 0, unless `permit_price` is set.
    const PRICE: f64 = 3000.0;
    /// Unless `permit_minutes` is set.
    const MINUTES: f64 = 120.0;
    /// When the player is told that it ends, and can buy the next one.
    const WARNING_SECONDS: f32 = 600.0;

    fn is_enabled() -> bool {
        Influence::is_enabled()
            && Settings::flag(Influence::SECTION, "permits", true)
            && GameApi::single_player()
    }
    /// Only factions with something to permit have them.
    pub fn are_sold_by(faction: ReputationGroupId) -> bool {
        Self::is_enabled() && GearScan::has_own_guns(faction)
    }
    pub fn minutes() -> i32 {
        Settings::number(Influence::SECTION, "permit_minutes", Self::MINUTES).max(1.0) as i32
    }
    /// What the player would pay now. None when the faction would not sell one.
    pub fn price_for(player: &ContentPlayer, faction: ReputationGroupId) -> Option<u32> {
        if !Self::are_sold_by(faction) {
            return None;
        }
        let normal = Settings::number(Influence::SECTION, "permit_price", Self::PRICE);
        Self::price(feelings_of(player, faction), normal)
    }
    /// How the player of a single player game stands with the faction, and the price if it would sell a permit.
    pub fn quote(faction: ReputationGroupId) -> Option<(Standing, Option<u32>)> {
        let player = FactionReport::player()?;
        let standing = standing_with(&player, faction);
        Some((standing, Self::price_for(&player, faction)))
    }
    /// Cheaper for those they like. Partners need none, and nobody sells to those who are unwelcome.
    fn price(feelings: f32, normal: f64) -> Option<u32> {
        (Standing::of(feelings, false) == Standing::Neutral).then(|| {
            let price = normal.max(0.0) * (1.0 - f64::from(feelings));
            TraderCargo::round_price(price.round() as u32)
        })
    }
    /// What one of the faction's people offers the player.
    pub fn offer(faction: ReputationGroupId, player: &ContentPlayer) -> Option<Rc<BribeOffer>> {
        if Self::seconds_left(player, faction) > Self::WARNING_SECONDS {
            return None;
        }
        let offer = BribeOffer::new();
        offer.cost.set(Self::price_for(player, faction)?);
        offer.faction.set(faction);
        offer.text_id.set(Self::OFFER_TEXT);
        offer
            .resentful_groups
            .borrow_mut()
            .fill(ReputationGroupId::none());
        offer.permit.set(true);
        Some(offer)
    }
    /// The faction and the price in an offer's text. None for the game's own offers.
    pub fn read_offer(text: &FormattedText) -> Option<(ReputationGroupId, u32)> {
        if text.string_id.get() != Self::OFFER_TEXT {
            return None;
        }
        let number = |kind| Some(text.find_argument(0, kind)?.number.get());
        Some((
            ReputationGroupId::new(number(FormattedArgumentType::ReputationGroup)?),
            number(FormattedArgumentType::Int)?,
        ))
    }
    /// Call when the player has paid.
    pub fn grant(player: &ContentPlayer, faction: ReputationGroupId) {
        let seconds = Self::minutes() as f32 * 60.0;
        *player
            .stats
            .permits
            .borrow_mut()
            .entry(faction)
            .or_default() += seconds;
        FactionReport::notice(
            format!(
                "{}: you have a permit for {}",
                FactionReport::faction_name(faction),
                Self::duration(Self::seconds_left(player, faction))
            ),
            ReportTone::Plain,
        );
    }
    /// Call as game time passes. Permits run only in space.
    pub fn update(player: &ContentPlayer, seconds: f32) {
        let in_space = player.get_ship().is_some();
        let was_in_space = WAS_IN_SPACE.replace(in_space);
        let arrived = in_space && !was_in_space;
        if !in_space || player.stats.permits.borrow().is_empty() || !Self::is_enabled() {
            return;
        }
        if arrived {
            for (faction, left) in Self::held(player) {
                FactionReport::notice(
                    format!(
                        "{}: your permit has {left} left",
                        FactionReport::faction_name(faction)
                    ),
                    ReportTone::Plain,
                );
            }
        }
        let mut news = Vec::new();
        player.stats.permits.borrow_mut().retain(|faction, left| {
            let before = *left;
            *left -= seconds;
            if *left <= 0.0 {
                news.push((*faction, "your permit has run out"));
            } else if before > Self::WARNING_SECONDS && *left <= Self::WARNING_SECONDS {
                news.push((*faction, "your permit runs out in 10 minutes"));
            }
            *left > 0.0
        });
        for (faction, text) in news {
            FactionReport::notice(
                format!("{}: {text}", FactionReport::faction_name(faction)),
                ReportTone::Fleeing,
            );
        }
    }
    fn seconds_left(player: &ContentPlayer, faction: ReputationGroupId) -> f32 {
        if !Self::is_enabled() {
            return 0.0;
        }
        player
            .stats
            .permits
            .borrow()
            .get(&faction)
            .copied()
            .unwrap_or_default()
    }
    pub fn is_held(player: &ContentPlayer, faction: ReputationGroupId) -> bool {
        Self::seconds_left(player, faction) > 0.0
    }
    /// Every permit and how long it still lasts, in words.
    pub fn held(player: &ContentPlayer) -> Vec<(ReputationGroupId, String)> {
        if !Self::is_enabled() {
            return Vec::new();
        }
        let permits = player.stats.permits.borrow();
        permits
            .iter()
            .map(|(faction, left)| (*faction, Self::duration(*left)))
            .collect()
    }
    /// How long the permit of a single player game's player still lasts, in words. None without one.
    pub fn time_left(faction: ReputationGroupId) -> Option<String> {
        let left = Self::seconds_left(&*FactionReport::player()?, faction);
        (left > 0.0).then(|| Self::duration(left))
    }
    /// Pirates scan for cargo that they want. A permit pays them off. For the others, contraband stays contraband.
    pub fn protects_cargo(faction: ReputationGroupId) -> bool {
        FactionProperties::find(faction)
            .is_some_and(|properties| properties.legality.get() == FactionLegality::Unlawful)
    }
    /// Whether a patrol of the faction lets the ship's cargo pass.
    pub fn lets_cargo_pass(faction: ReputationGroupId, ship: ObjectId) -> bool {
        ContentPlayer::find_by_ship(ship).is_some_and(|player| {
            NicknameId::is_null(player.mission.get())
                && Self::protects_cargo(faction)
                && Self::is_held(&player, faction)
        })
    }
    fn duration(seconds: f32) -> String {
        let minutes = (seconds / 60.0).ceil() as i32;
        match (minutes / 60, minutes % 60) {
            (0, minutes) => format!("{minutes} min"),
            (hours, 0) => format!("{hours} h"),
            (hours, minutes) => format!("{hours} h {minutes} min"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_players_pay_less_the_better_they_are_liked() {
        assert_eq!(Permits::price(0.0, 3000.0), Some(3000));
        assert_eq!(Permits::price(0.5, 3000.0), Some(1500));
        assert_eq!(Permits::price(-0.1, 3000.0), Some(3300));
        assert_eq!(Permits::price(-0.3, 3000.0), None);
        assert_eq!(Permits::price(0.7, 3000.0), None);
    }
    #[test]
    fn an_offer_keeps_its_faction_and_price() {
        let faction = ReputationGroupId::new(7);
        let text = FormattedText::new();
        text.begin_mad_lib(Permits::OFFER_TEXT);
        text.append_reputation_group(faction);
        text.append_int(3300);
        assert!(Permits::read_offer(&text) == Some((faction, 3300)));
        text.begin_mad_lib(StringId(16100));
        assert!(Permits::read_offer(&text).is_none());
    }
    #[test]
    fn time_is_told_in_hours_and_minutes() {
        assert_eq!(Permits::duration(7200.0), "2 h");
        assert_eq!(Permits::duration(5000.0), "1 h 24 min");
        assert_eq!(Permits::duration(30.0), "1 min");
    }
}
