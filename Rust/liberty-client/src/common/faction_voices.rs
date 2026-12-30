//! Liberty-Factions: voices with recordings that are part of the program, so that the game's folder stays as it is.
//!
//! `faction_voices/README.md` says how they were made.

use crate::common::ArchetypeClientVoiceArchetype;
use crate::common::VoiceMessage;
use crate::common::VoiceProfile;
use liberty_game::common::CacheString;
use liberty_game::common::IdString;
use liberty_game::common::NicknameId;
use liberty_game::content::TollCollector;
use liberty_game::content::TollEvent;

macro_rules! recording {
    ($name:literal) => {
        ($name, include_bytes!(concat!("faction_voices/", $name)))
    };
}

const RECORDINGS: &[(&str, &[u8])] = &[
    recording!("walt_toll_paid_01.wav"),
    recording!("walt_toll_paid_02.wav"),
    recording!("walt_toll_paid_03.wav"),
    recording!("walt_toll_owed_01.wav"),
    recording!("walt_toll_owed_02.wav"),
    recording!("walt_toll_owed_03.wav"),
    recording!("walt_toll_closed_01.wav"),
    recording!("walt_toll_closed_02.wav"),
    recording!("walt_toll_settled_01.wav"),
    recording!("walt_toll_settled_02.wav"),
    recording!("dolores_toll_paid_01.wav"),
    recording!("dolores_toll_paid_02.wav"),
    recording!("dolores_toll_paid_03.wav"),
    recording!("dolores_toll_owed_01.wav"),
    recording!("dolores_toll_owed_02.wav"),
    recording!("dolores_toll_owed_03.wav"),
    recording!("dolores_toll_closed_01.wav"),
    recording!("dolores_toll_closed_02.wav"),
    recording!("dolores_toll_settled_01.wav"),
    recording!("dolores_toll_settled_02.wav"),
];

/// Above the game's limit for lines that are dropped while another one plays, so that these wait for their turn.
const PRIORITY: i8 = -2;
/// The pilots have -6. These recordings are a little quieter.
const ATTENUATION: i8 = -4;
/// Tells a recording from a file in the game's folder.
const PREFIX: &str = "liberty-factions:";

pub(crate) struct FactionVoices;

impl FactionVoices {
    /// Adds the voices. Call after the game's own are loaded.
    pub fn register() {
        for collector in TollCollector::ALL {
            let profile = VoiceProfile::new();
            profile.nickname.set(IdString {
                id: NicknameId::create(Some(collector.voice())),
            });
            *profile.name.borrow_mut() = CacheString::new_text(Some(collector.voice()));
            *profile.scripts.borrow_mut() = head_movements(collector);
            let Some(profile) = VoiceProfile::register(&profile) else {
                continue;
            };
            for line in TollEvent::ALL.into_iter().flat_map(TollEvent::lines) {
                let id = NicknameId::create(Some(&line));
                let message = VoiceMessage::new(profile.clone());
                message.base.base.nickname.set(IdString { id });
                message.priority.set(PRIORITY);
                message.attenuation.set(ATTENUATION);
                profile.set_file(id, format!("{PREFIX}{}", file_name(collector, &line)));
                profile.add(id, &message);
            }
        }
    }
    /// The contents of a recording. None for a file in the game's folder.
    pub fn read(file: &str) -> Option<Vec<u8>> {
        let name = file.strip_prefix(PREFIX)?;
        RECORDINGS
            .iter()
            .find(|(recording, _)| *recording == name)
            .map(|(_, contents)| contents.to_vec())
    }
}

/// Such as "walt_toll_paid_01.wav".
fn file_name(collector: TollCollector, line: &str) -> String {
    let strip = |name: &str| name.trim_start_matches("lf_").to_string();
    format!("{}_{}.wav", strip(collector.voice()), strip(line))
}

/// Collectors move like the game's pilots.
fn head_movements(collector: TollCollector) -> Vec<String> {
    let pilot = match collector {
        TollCollector::Walt => "pilot_f_mil_m01",
        TollCollector::Dolores => "pilot_f_leg_f01",
    };
    VoiceProfile::find(NicknameId::create(Some(pilot)))
        .map(|profile| profile.get_scripts())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_has_a_recording() {
        FactionVoices::register();
        let mut count = 0;
        for collector in TollCollector::ALL {
            let profile = VoiceProfile::find(NicknameId::create(Some(collector.voice()))).unwrap();
            for line in TollEvent::ALL.into_iter().flat_map(TollEvent::lines) {
                let id = NicknameId::create(Some(&line));
                assert!(profile.find_line(id).is_some(), "{line}");
                let contents = FactionVoices::read(&profile.get_file(id));
                assert!(
                    contents.is_some_and(|bytes| bytes.starts_with(b"RIFF")),
                    "{line}"
                );
                count += 1;
            }
        }
        assert_eq!(count, RECORDINGS.len());
        assert!(FactionVoices::read("audio\\sounds\\engine.wav").is_none());
        VoiceProfile::shutdown();
    }
}
