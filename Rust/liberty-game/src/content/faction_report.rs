//! Liberty-Factions: the live numbers behind the faction systems, for the debug panel.
//!
//! This only reads the game. The client draws it (`faction_panel.rs`).

use crate::common::Reputation;
use crate::common::ReputationGroupId;
use crate::common::StringId;
use crate::common::ai::BehaviorManager;
use crate::common::ai::BehaviorType;
use crate::common::ai::FleeBehavior;
use crate::content::ContentModule;
use crate::content::ControlledObject;
use crate::content::Heat;
use crate::content::HeatLevel;
use crate::content::Influence;
use crate::content::NpcShip;
use crate::content::Permits;
use crate::content::ReputationInstance;
use crate::content::Standing;
use crate::content::players::CombatRating;
use crate::content::players::ContentPlayer;
use crate::content::systems::SystemInfo;
use crate::server::GameApi;
use crate::server::Reputations;
use crate::server::space::ServerSpace;
use liberty_platform::Log;
use liberty_platform::clock;
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

type Namer = fn(ReputationGroupId) -> String;
type TextLoader = fn(StringId) -> Option<String>;

thread_local! {
    static EVENTS: RefCell<VecDeque<(f64, String)>> = const { RefCell::new(VecDeque::new()) };
    static NOTICES: RefCell<Vec<ReportLine>> = const { RefCell::new(Vec::new()) };
    static NAMER: Cell<Option<Namer>> = const { Cell::new(None) };
    static TEXTS: Cell<Option<TextLoader>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportTone {
    Title,
    Plain,
    Friendly,
    Hostile,
    Fleeing,
}

/// A line of the panel. A line of one cell runs the full width, others line up in columns.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportLine {
    pub tone: ReportTone,
    pub cells: Vec<String>,
}

impl ReportLine {
    fn new(tone: ReportTone, cells: impl IntoIterator<Item = String>) -> Self {
        Self {
            tone,
            cells: cells.into_iter().collect(),
        }
    }
    fn heading<const COUNT: usize>(cells: [&str; COUNT]) -> Self {
        Self::new(ReportTone::Title, cells.map(str::to_string))
    }
    fn text(text: impl Into<String>) -> Self {
        Self::new(ReportTone::Plain, [text.into()])
    }
}

pub struct FactionReport;

impl FactionReport {
    const FACTIONS: usize = 6;
    const PILOTS: usize = 8;
    const EVENTS: usize = 6;

    /// Lets the client, which has the text resources, name the factions.
    pub fn set_namer(namer: Namer) {
        NAMER.with(|cell| cell.set(Some(namer)));
    }
    /// Lets the client load the game's own texts.
    pub fn set_texts(loader: TextLoader) {
        TEXTS.with(|cell| cell.set(Some(loader)));
    }
    pub fn text(id: StringId) -> Option<String> {
        TEXTS.with(Cell::get).and_then(|loader| loader(id))
    }
    pub fn faction_name(faction: ReputationGroupId) -> String {
        NAMER
            .with(Cell::get)
            .map(|namer| namer(faction))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| Influence::faction_name(faction))
    }
    /// Writes an event to the log and keeps it for the panel.
    #[track_caller]
    pub fn event(text: String) {
        Log::notice(&text);
        EVENTS.with(|events| {
            let mut events = events.borrow_mut();
            events.push_front((clock::timestamp(), text));
            events.truncate(Self::EVENTS);
        });
    }
    /// An event that the player is told about, panel or not.
    #[track_caller]
    pub fn notice(text: String, tone: ReportTone) {
        let line = ReportLine::new(tone, [text.clone()]);
        NOTICES.with(|notices| notices.borrow_mut().push(line));
        Self::event(text);
    }
    /// The notices since the last call.
    pub fn take_notices() -> Vec<ReportLine> {
        NOTICES.with(|notices| std::mem::take(&mut *notices.borrow_mut()))
    }
    pub fn clear() {
        NOTICES.with(|notices| notices.borrow_mut().clear());
        EVENTS.with(|events| events.borrow_mut().clear());
    }
    pub fn lines() -> Vec<ReportLine> {
        if !Influence::is_enabled() {
            return vec![ReportLine::text(
                "Faction systems are off. Set enabled = true under [Factions] in Liberty.ini.",
            )];
        }
        let mut lines = Vec::new();
        match Self::player() {
            Some(player) => {
                Self::add_rating(&player, &mut lines);
                for (faction, left) in Permits::held(&player) {
                    lines.push(ReportLine::text(format!(
                        "{} permit: {left} left",
                        Self::faction_name(faction)
                    )));
                }
                match player.get_system() {
                    Some(system) if player.get_ship().is_some() => {
                        Self::add_shares(&player, &system, &mut lines);
                        Self::add_heat(&system, &mut lines);
                        Self::add_pilots(&player, &system, &mut lines);
                    }
                    _ => lines.push(ReportLine::text("Not in space")),
                }
            }
            None => lines.push(ReportLine::text("No single player game is running")),
        }
        Self::add_events(clock::timestamp(), &mut lines);
        lines
    }
    pub(crate) fn player() -> Option<Rc<ContentPlayer>> {
        if !GameApi::single_player() {
            return None;
        }
        let module = ContentModule::try_current()?;
        let players = module.players.try_borrow().ok()?;
        players.values().next().cloned()
    }
    fn add_rating(player: &ContentPlayer, lines: &mut Vec<ReportLine>) {
        let mut seen = 0.0f32;
        Reputations::get_rank(player.get_reputation(), &mut seen);
        lines.push(ReportLine::text(if CombatRating::is_enabled() {
            format!(
                "Combat rating {:.2}, pilots see strength {seen:.0}",
                player.get_combat_rating()
            )
        } else {
            format!("Combat rating off, pilots see strength {seen:.0} from net worth")
        }));
    }
    fn add_shares(player: &ContentPlayer, system: &SystemInfo, lines: &mut Vec<ReportLine>) {
        let id = system.get_id();
        lines.push(ReportLine::heading([
            &Influence::system_name(id),
            "Share",
            "Standing",
        ]));
        for (faction, share) in Influence::ranked(id).into_iter().take(Self::FACTIONS) {
            let mut standing = 0.0f32;
            Reputations::get_reputation_group_feelings(
                player.get_reputation(),
                faction,
                &mut standing,
            );
            lines.push(ReportLine::new(
                Self::attitude_tone(standing),
                [
                    Self::faction_name(faction),
                    format!("{:.1}%", share * 100.0),
                    format!("{} {standing:+.2}", Standing::of(standing, false).name()),
                ],
            ));
        }
    }
    fn add_heat(system: &SystemInfo, lines: &mut Vec<ReportLine>) {
        let ranked = Heat::ranked(system.get_id());
        if ranked.is_empty() {
            return;
        }
        lines.push(ReportLine::heading(["Heat", "Level", "Kills"]));
        for (faction, heat) in ranked.into_iter().take(Self::FACTIONS) {
            let level = Heat::level_of(heat);
            lines.push(ReportLine::new(
                match level {
                    HeatLevel::Calm => ReportTone::Plain,
                    HeatLevel::Noticed => ReportTone::Fleeing,
                    HeatLevel::Wanted | HeatLevel::Hunted => ReportTone::Hostile,
                },
                [
                    Self::faction_name(faction),
                    format!("{level:?}"),
                    format!("{heat:.1}/{:.0}", Heat::MAX),
                ],
            ));
        }
    }
    fn add_pilots(player: &ContentPlayer, system: &SystemInfo, lines: &mut Vec<ReportLine>) {
        let Ok(ships) = system.ships.try_borrow().map(|ships| ships.clone()) else {
            return;
        };
        let position = player.get_position();
        let mut pilots: Vec<_> = ships
            .into_iter()
            .map(|ship| (ship.get_position().distance(position), ship))
            .collect();
        pilots.sort_by(|first, second| first.0.total_cmp(&second.0));
        lines.push(ReportLine::heading([
            "Nearest pilots",
            "Level",
            "Range",
            "Threat",
            "Flees above",
            "Doing",
        ]));
        for (range, ship) in pilots.into_iter().take(Self::PILOTS) {
            if let Some(line) = Self::pilot_line(player, &ship, range) {
                lines.push(line);
            }
        }
    }
    fn pilot_line(player: &ContentPlayer, ship: &NpcShip, range: f32) -> Option<ReportLine> {
        let object = ServerSpace::get_live_object(ship.get_id())?;
        let manager = BehaviorManager::get_or_create(Some(&object))?;
        let cutoff = FleeBehavior::threat_cutoff(&manager);
        let behavior = manager.current_behavior.get();
        let mut attitude = 0.0f32;
        Reputations::get_attitude(
            ship.required_reputation().get_reputation(),
            player.get_reputation(),
            &mut attitude,
        );
        Some(ReportLine::new(
            if behavior == BehaviorType::Flee {
                ReportTone::Fleeing
            } else {
                Self::attitude_tone(attitude)
            },
            [
                Self::faction_name(ship.get_affiliation()),
                ship.get_rank().to_string(),
                Self::range_text(range),
                format!("{:.0}%", manager.pilot.targets.threat.get() * 100.0),
                Self::cutoff_text(cutoff),
                format!("{behavior:?}"),
            ],
        ))
    }
    fn add_events(now: f64, lines: &mut Vec<ReportLine>) {
        EVENTS.with(|events| {
            let events = events.borrow();
            if events.is_empty() {
                return;
            }
            lines.push(ReportLine::heading(["Recent"]));
            for (time, text) in events.iter() {
                lines.push(ReportLine::text(format!(
                    "{} ago: {text}",
                    Self::age_text(now - time)
                )));
            }
        });
    }
    fn attitude_tone(attitude: f32) -> ReportTone {
        if attitude <= Reputation::HOSTILE_REPUTATION {
            ReportTone::Hostile
        } else if attitude >= Reputation::FRIENDLY_REPUTATION {
            ReportTone::Friendly
        } else {
            ReportTone::Plain
        }
    }
    fn range_text(range: f32) -> String {
        if range < 1000.0 {
            format!("{range:.0} m")
        } else {
            format!("{:.1} km", range / 1000.0)
        }
    }
    /// The threat is a share of the total strength, so it cannot go above 100%.
    fn cutoff_text(cutoff: f32) -> String {
        if cutoff >= 1.0 {
            "never".to_string()
        } else {
            format!("{:.0}%", cutoff * 100.0)
        }
    }
    fn age_text(seconds: f64) -> String {
        if seconds < 60.0 {
            format!("{:.0} s", seconds.max(0.0).floor())
        } else {
            format!("{:.0} min", (seconds / 60.0).floor())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_events_are_kept() {
        FactionReport::clear();
        for number in 0..10 {
            FactionReport::event(format!("event {number}"));
        }
        let mut lines = Vec::new();
        FactionReport::add_events(clock::timestamp(), &mut lines);
        assert_eq!(lines.len(), 1 + FactionReport::EVENTS);
        assert!(lines[1].cells[0].ends_with("event 9"));
        assert!(lines[6].cells[0].ends_with("event 4"));
    }
    #[test]
    fn a_notice_is_told_once() {
        FactionReport::clear();
        FactionReport::notice("stay out".to_string(), ReportTone::Hostile);
        assert_eq!(FactionReport::take_notices().len(), 1);
        assert!(FactionReport::take_notices().is_empty());
    }
    #[test]
    fn attitudes_have_the_games_limits() {
        assert_eq!(FactionReport::attitude_tone(-0.6), ReportTone::Hostile);
        assert_eq!(FactionReport::attitude_tone(-0.59), ReportTone::Plain);
        assert_eq!(FactionReport::attitude_tone(0.6), ReportTone::Friendly);
    }
    #[test]
    fn numbers_are_short() {
        assert_eq!(FactionReport::range_text(640.4), "640 m");
        assert_eq!(FactionReport::range_text(2340.0), "2.3 km");
        assert_eq!(FactionReport::cutoff_text(0.85), "85%");
        assert_eq!(FactionReport::cutoff_text(1.0), "never");
        assert_eq!(FactionReport::age_text(59.9), "59 s");
        assert_eq!(FactionReport::age_text(125.0), "2 min");
    }
}
