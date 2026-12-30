//! Liberty-Factions: what each faction controls, how, and where, from `faction_profiles.ini`.

use crate::common::ReputationGroupId;
use crate::content::Influence;
use liberty_files::ini::IniReader;
use std::collections::BTreeMap;
use std::rc::Rc;

const PROFILES: &str = include_str!("faction_profiles.ini");

thread_local! {
    static FACTIONS: BTreeMap<String, Rc<FactionProfile>> = FactionProfile::read_all(PROFILES);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactionProfile {
    pub nickname: String,
    /// The nickname of the base where its leaders are, or empty.
    pub hq: String,
    pub methods: Vec<String>,
    /// Commodities it is the source of, by nickname.
    pub makes: Vec<String>,
    /// Commodities it has to buy, by nickname.
    pub needs: Vec<String>,
    /// The nicknames of the systems where it runs bases.
    pub territory: Vec<String>,
    pub culture: String,
}

impl FactionProfile {
    pub fn find(faction: ReputationGroupId) -> Option<Rc<Self>> {
        Self::find_nickname(&Influence::faction_name(faction))
    }
    pub fn find_nickname(nickname: &str) -> Option<Rc<Self>> {
        FACTIONS.with(|factions| factions.get(&nickname.to_ascii_lowercase()).cloned())
    }
    /// Every faction that has a profile.
    pub fn nicknames() -> Vec<String> {
        FACTIONS.with(|factions| factions.keys().cloned().collect())
    }
    fn read_all(text: &str) -> BTreeMap<String, Rc<Self>> {
        let mut ini = IniReader::new();
        ini.open_text(text.as_bytes());
        let mut factions = BTreeMap::new();
        while ini.read_header() {
            if ini.is_header("Faction") {
                let profile = Self::read(&mut ini);
                factions.insert(profile.nickname.clone(), Rc::new(profile));
            }
        }
        factions
    }
    fn read(ini: &mut IniReader) -> Self {
        let mut profile = Self::default();
        while ini.read_value() {
            let list = |ini: &IniReader| {
                (0..ini.parameter_count())
                    .map(|index| ini.get_string(index))
                    .collect()
            };
            if ini.is_value("nickname") {
                profile.nickname = ini.get_string(0).to_ascii_lowercase();
            } else if ini.is_value("hq") {
                profile.hq = ini.get_string(0);
            } else if ini.is_value("methods") {
                profile.methods = list(ini);
            } else if ini.is_value("makes") {
                profile.makes = list(ini);
            } else if ini.is_value("needs") {
                profile.needs = list(ini);
            } else if ini.is_value("territory") {
                profile.territory = list(ini);
            } else if ini.is_value("culture") {
                profile.culture = ini.get_string(0);
            }
        }
        profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const METHODS: [&str; 12] = [
        "bounty",
        "farming",
        "manufacturing",
        "military",
        "mining",
        "piracy",
        "policing",
        "research",
        "salvage",
        "smuggling",
        "tourism",
        "trade",
    ];

    #[test]
    fn every_profile_is_usable() {
        let factions = FactionProfile::read_all(PROFILES);
        assert_eq!(factions.len(), PROFILES.matches("\n[Faction]").count());
        for (nickname, profile) in &factions {
            assert!(nickname.ends_with("_grp"), "{nickname}");
            assert!(!profile.methods.is_empty(), "{nickname}");
            assert!(!profile.culture.is_empty(), "{nickname}");
            for method in &profile.methods {
                assert!(METHODS.contains(&method.as_str()), "{nickname}: {method}");
            }
            for good in profile.makes.iter().chain(&profile.needs) {
                assert!(good.starts_with("commodity_"), "{nickname}: {good}");
            }
            for good in &profile.makes {
                assert!(!profile.needs.contains(good), "{nickname}: {good}");
            }
        }
    }
    #[test]
    fn the_junkers_salvage_from_rochester() {
        let junkers = FactionProfile::find_nickname("FC_J_grp").expect("The Junkers are listed.");
        assert_eq!(junkers.hq, "Li01_13_Base");
        assert_eq!(junkers.methods, ["salvage", "smuggling"]);
        assert_eq!(junkers.makes, ["commodity_scrap_metal"]);
        assert!(junkers.territory.contains(&"Li01".to_string()));
    }
    #[test]
    fn an_unknown_faction_has_none() {
        assert!(FactionProfile::find_nickname("no_such_grp").is_none());
    }
}
