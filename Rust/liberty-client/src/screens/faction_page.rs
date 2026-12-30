//! Liberty-Factions: the player's standing and the faction's profile, for the reputation screen.

use crate::common::ResourceStrings;
use crate::interface::RichText;
use crate::screens::append_style;
use crate::screens::styled_list;
use liberty_game::common::ArchetypeId;
use liberty_game::common::FormattedText;
use liberty_game::common::GoodList;
use liberty_game::common::RenderDisplayList;
use liberty_game::common::Reputation;
use liberty_game::common::ReputationGroupId;
use liberty_game::common::StringId;
use liberty_game::common::TextStyle;
use liberty_game::common::Universe;
use liberty_game::content::FactionProfile;
use liberty_game::content::GearScan;
use liberty_game::content::Influence;
use liberty_game::content::Permits;
use liberty_game::content::Standing;
use liberty_game::content::Tolls;
use liberty_game::server::GameApi;
use std::rc::Rc;

const NAME_LENGTH: i32 = 128;

fn is_shown() -> bool {
    GameApi::single_player() && Influence::is_enabled()
}

/// A faction's name in the list, with the player's standing. None leaves the game's own.
pub(crate) fn faction_label(faction: ReputationGroupId, reputation: f32) -> Option<String> {
    if !is_shown() {
        return None;
    }
    let name = faction_name(faction);
    if name.is_empty() {
        return None;
    }
    Some(format!(
        "{name}: {}{}",
        Standing::of(reputation, false).name(),
        if Permits::time_left(faction).is_some() {
            ", permit"
        } else {
            ""
        }
    ))
}

/// A faction's short name where that is enough to tell it from the others.
pub(crate) fn faction_name(faction: ReputationGroupId) -> String {
    load_text(if needs_full_name(&Influence::faction_name(faction)) {
        Reputation::get_name(faction)
    } else {
        Reputation::get_short_name(faction)
    })
    .unwrap_or_default()
}

/// The houses' police and navies share their short names.
fn needs_full_name(nickname: &str) -> bool {
    let house = ["li_", "br_", "ku_", "rh_"]
        .iter()
        .any(|house| nickname.starts_with(house));
    house && (nickname.ends_with("_p_grp") || nickname.ends_with("_n_grp"))
}

/// What comes before the game's own text about a faction.
pub(crate) fn faction_page(faction: ReputationGroupId, reputation: f32) -> Option<String> {
    if !is_shown() {
        return None;
    }
    let mut lines = vec![standing_line(reputation)];
    let debt = Tolls::debt_to(faction);
    if debt > 0 {
        lines.push(format!("You owe: {debt} credits"));
    }
    lines.extend(permit_line(faction));
    if let Some(profile) = FactionProfile::find(faction) {
        let goods = |nicknames: &[String]| join(nicknames.iter().map(|good| good_name(good)));
        let systems = join(profile.territory.iter().map(|system| system_name(system)));
        let entries = [
            ("Lives by", join(profile.methods.iter().cloned())),
            ("Controls", goods(&profile.makes)),
            ("Needs", goods(&profile.needs)),
            ("Headquarters", base_name(&profile.hq)),
            ("Bases in", systems),
        ];
        for (title, text) in entries {
            if !text.is_empty() {
                lines.push(format!("{title}: {text}"));
            }
        }
    }
    Some(lines.join("\n") + "\n\n")
}

/// Whether the player has the faction's permit, or could buy one.
fn permit_line(faction: ReputationGroupId) -> Option<String> {
    if !Permits::are_sold_by(faction) {
        return None;
    }
    if let Some(left) = Permits::time_left(faction) {
        return Some(format!("Permit: {left} left"));
    }
    let (standing, price) = Permits::quote(faction)?;
    Some(match price {
        Some(price) => format!(
            "Permit: {} credits, from their people in bars",
            with_commas(price)
        ),
        None if standing > Standing::Neutral => "Permit: partners need none".to_string(),
        None => "Permit: only sold to those who are at least Neutral".to_string(),
    })
}

/// An offer to sell a permit. None for the game's own offers.
pub(crate) fn permit_offer_list(text: &FormattedText) -> Option<Rc<dyn RenderDisplayList>> {
    let (faction, price) = Permits::read_offer(text)?;
    let pirates = Permits::protects_cargo(faction);
    let list = styled_list(TextStyle::Heading);
    let add = |style: TextStyle, text: &str| {
        append_style(&list, style);
        RichText::read_text(text, text.encode_utf16().count() as u32, &list, false);
    };
    let name = load_text(Reputation::get_name(faction)).unwrap_or_else(|| faction_name(faction));
    add(TextStyle::Heading, &format!("{name}\n"));
    add(
        TextStyle::Text,
        if pirates {
            "\"Our guns, our space, our rules. Fly through with either and somebody is going to stop you. Pay up \
             front and nobody does.\"\n\n"
        } else {
            "\"We keep track of who carries our weapons. Take out a permit and our patrols will have no questions \
             for you.\"\n\n"
        },
    );
    add(TextStyle::Heading, "What you get\n");
    add(TextStyle::Text, "Carry any of our guns without a fine\n");
    if pirates {
        add(TextStyle::Text, "Our patrols leave your cargo alone\n");
    }
    add(TextStyle::Heading, "\nTerms\n");
    add(
        TextStyle::Text,
        &format!(
            "Good for {} in space\n{} credits, paid now\n",
            duration_words(Permits::minutes()),
            with_commas(price)
        ),
    );
    Some(list)
}

fn duration_words(minutes: i32) -> String {
    match (minutes / 60, minutes % 60) {
        (1, 0) => "1 hour".to_string(),
        (hours, 0) => format!("{hours} hours"),
        _ => format!("{minutes} minutes"),
    }
}

/// Such as "3,000".
fn with_commas(number: u32) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// What comes before the game's own text about an item: whose gun it is, and whether the player may carry it.
pub(crate) fn faction_item_text(item: ArchetypeId) -> Option<String> {
    let (faction, needed, standing) = GearScan::owner_of_gun(item)?;
    let permission = match Permits::time_left(faction) {
        Some(left) if needed > standing => format!("Covered by your permit, {left} left"),
        _ => permission_line(needed, standing),
    };
    Some(format!(
        "Faction: {}\n{permission}\n\n",
        faction_name(faction)
    ))
}

fn permission_line(needed: f32, standing: f32) -> String {
    if needed <= Reputation::MIN_REPUTATION {
        "Anyone may carry it".to_string()
    } else if needed <= standing {
        format!("Standing needed: {needed:+.2}. Yours is {standing:+.2}, so you may carry it")
    } else {
        format!(
            "Standing needed: {needed:+.2}. Yours is {standing:+.2}, so their patrols will fine you"
        )
    }
}

fn standing_line(reputation: f32) -> String {
    let standing = Standing::of(reputation, false);
    let next = standing
        .next()
        .map(|(next, from)| format!(". {} above {from:+.2}", next.name()))
        .unwrap_or_default();
    format!("Standing: {} ({reputation:+.2}){next}", standing.name())
}

fn join(names: impl Iterator<Item = String>) -> String {
    names
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn load_text(name: StringId) -> Option<String> {
    if name == StringId::None {
        return None;
    }
    let text = ResourceStrings::load(name, NAME_LENGTH);
    (!text.trim().is_empty()).then_some(text)
}

fn good_name(nickname: &str) -> String {
    GoodList::find_by_nickname(Some(nickname))
        .and_then(|good| load_text(good.ids_name.get()))
        .unwrap_or_default()
}

fn base_name(nickname: &str) -> String {
    Universe::get_base(Universe::get_base_id(Some(nickname)))
        .and_then(|base| load_text(base.get_name()))
        .unwrap_or_default()
}

fn system_name(nickname: &str) -> String {
    Universe::get_system(Universe::get_system_id(Some(nickname)))
        .and_then(|system| load_text(system.get_name()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_and_times_are_easy_to_read() {
        assert_eq!(with_commas(950), "950");
        assert_eq!(with_commas(3000), "3,000");
        assert_eq!(with_commas(1234567), "1,234,567");
        assert_eq!(duration_words(120), "2 hours");
        assert_eq!(duration_words(60), "1 hour");
        assert_eq!(duration_words(90), "90 minutes");
    }
    #[test]
    fn an_item_says_whether_it_may_be_carried() {
        assert_eq!(permission_line(-1.0, -0.9), "Anyone may carry it");
        assert!(permission_line(0.2, 0.2).ends_with("you may carry it"));
        assert!(permission_line(0.0, -0.1).ends_with("fine you"));
    }
    #[test]
    fn the_standing_says_what_comes_next() {
        assert_eq!(
            standing_line(-0.3),
            "Standing: Unwelcome (-0.30). Neutral above -0.20"
        );
        assert_eq!(standing_line(0.91), "Standing: Partner (+0.91)");
    }
    #[test]
    fn only_house_forces_need_the_full_name() {
        assert!(needs_full_name("ku_p_grp"));
        assert!(needs_full_name("li_n_grp"));
        assert!(!needs_full_name("li_lsf_grp"));
        assert!(!needs_full_name("fc_j_grp"));
    }
    #[test]
    fn missing_names_are_left_out() {
        let names = ["Texas", "", "Hudson"].map(str::to_string);
        assert_eq!(join(names.into_iter()), "Texas, Hudson");
    }
}
