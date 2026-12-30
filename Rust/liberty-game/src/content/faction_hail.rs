//! Liberty-Factions: a faction's base or trade lane speaks to the player, with the voice, face and recorded lines of its pilots.

use crate::common::Costume;
use crate::common::Gender;
use crate::common::ObjectId;
use crate::common::Reputation;
use crate::common::ReputationGroupId;
use crate::common::StringId;
use crate::content::TollCollector;
use crate::content::TollEvent;
use crate::content::VoiceFlags;
use crate::content::VoiceProperties;
use crate::content::comms::GcsLineBase;
use crate::content::comms::GcsLineParts;
use crate::content::players::ContentPlayer;
use crate::content::random_missions::FactionProperties;
use crate::content::space::VoiceLines;
use crate::server::CommResult;
use crate::server::GameApi;
use crate::server::messages::CommCompleteMessage;
use crate::server::space::CommSpeaker;
use crate::server::space::SpaceObjects;
use std::cell::Cell;

thread_local! {
    static CALL: Cell<Option<Call>> = const { Cell::new(None) };
}

/// A hail that the player may not have heard yet.
#[derive(Clone, Copy, PartialEq)]
struct Call {
    hail: FactionHail,
    faction: ReputationGroupId,
    sender: ObjectId,
    receiver: ObjectId,
    line: u32,
    age: f32,
    /// Seconds until it is repeated. None unless the client dropped it.
    repeat_in: Option<f32>,
}

impl Call {
    /// What is left of the call when the client is done with a line.
    fn after(self, line: u32, sender: ObjectId, result: CommResult) -> Option<Self> {
        if line != self.line || sender != self.sender {
            return Some(self);
        }
        (result == CommResult::CutOff).then_some(Self {
            repeat_in: Some(FactionHail::REPEAT_SECONDS),
            ..self
        })
    }
    /// The call after some time, unless it is too old to matter.
    fn wait(self, seconds: f32) -> Option<Self> {
        let age = self.age + seconds;
        (age < self.hail.give_up_seconds()).then_some(Self {
            age,
            repeat_in: self.repeat_in.map(|left| left - seconds),
            ..self
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactionHail {
    /// Such as "You should just steer clear while you still can."
    KeepOut,
    /// Such as "You just made a big mistake."
    Offended,
    /// Such as "This is where you die."
    Attack,
    /// Such as "Well, you're smarter than I thought." Fines come from a ship, in the voice of its pilot.
    FinePaid,
    /// Such as "Alright, you win... today."
    FineOwed,
    /// From a toll collector, or else a line that the pilots have for cargo scans.
    Toll(TollEvent),
}

impl FactionHail {
    const DELAY_SECONDS: f32 = 0.5;
    const REPEAT_SECONDS: f32 = 1.0;

    fn line(self) -> &'static str {
        match self {
            Self::KeepOut | Self::Toll(TollEvent::Closed) => "gcs_dhail_angry_response",
            Self::Offended => "gcs_scan_angry",
            Self::Attack => "rms_smallshiptaunt",
            Self::FinePaid | Self::Toll(TollEvent::Paid | TollEvent::Settled) => "gcs_scan_happy",
            Self::FineOwed | Self::Toll(TollEvent::Owed) => "gcs_scan_comply",
        }
    }
    fn is_from_ship(self) -> bool {
        matches!(self, Self::FinePaid | Self::FineOwed)
    }
    fn is_about_territory(self) -> bool {
        matches!(self, Self::KeepOut | Self::Offended | Self::Attack)
    }
    /// How long the hail makes sense. A ship on a lane is soon far away.
    fn give_up_seconds(self) -> f32 {
        if self.is_about_territory() {
            30.0
        } else {
            10.0
        }
    }
    pub fn clear() {
        CALL.set(None);
    }
    /// Call when the player is not in space where they are unwelcome.
    pub fn leave_territory() {
        CALL.set(CALL.get().filter(|call| !call.hail.is_about_territory()));
    }
    /// Sends the line from an object to a ship. Nothing happens when the faction has no voice for it.
    ///
    /// The client drops a quiet line while another one plays, such as the clearance to launch. The hail is then
    /// repeated until it is heard.
    pub fn send(self, faction: ReputationGroupId, sender: ObjectId, receiver: ObjectId) {
        CALL.set(self.speak(faction, sender, receiver).map(|line| Call {
            hail: self,
            faction,
            sender,
            receiver,
            line,
            age: 0.0,
            repeat_in: None,
        }));
    }
    /// Call when the client is done with a line.
    pub fn comm_done(done: &CommCompleteMessage) {
        CALL.set(
            CALL.get()
                .and_then(|call| call.after(done.line.get(), done.sender.get(), done.result.get())),
        );
    }
    /// Call as game time passes.
    pub fn update(player: &ContentPlayer, seconds: f32) {
        if player.get_ship().is_none() {
            Self::clear();
            return;
        }
        let mut call = CALL.get().and_then(|call| call.wait(seconds));
        if let Some(again) = call.filter(|call| call.repeat_in.is_some_and(|left| left <= 0.0)) {
            call = again
                .hail
                .speak(again.faction, again.sender, again.receiver)
                .map(|line| Call {
                    line,
                    repeat_in: None,
                    ..again
                });
        }
        CALL.set(call);
    }
    /// Returns the line that was sent.
    fn speak(
        self,
        faction: ReputationGroupId,
        sender: ObjectId,
        receiver: ObjectId,
    ) -> Option<u32> {
        let properties = FactionProperties::find(faction)?;
        let (voice, line, gender) = self.pick_line(faction, &properties, sender)?;
        let mut costume = Costume::new();
        properties.pick_costume(gender, &mut costume);
        VoiceLines::send_npc_comm(
            sender,
            receiver,
            &[line],
            CommSpeaker {
                voice,
                // A ship's pilot already has a face.
                costume: (!self.is_from_ship()).then_some(costume),
                name: Reputation::get_short_name(faction),
            },
            StringId(GcsLineBase::TEXT_BASE.0 + 1),
            Self::DELAY_SECONDS,
            true,
        );
        Some(line)
    }
    /// The voice, the line and the speaker's gender.
    fn pick_line(
        self,
        faction: ReputationGroupId,
        properties: &FactionProperties,
        sender: ObjectId,
    ) -> Option<(u32, u32, Gender)> {
        if let Self::Toll(event) = self
            && TollCollector::works_for(faction)
        {
            let (collector, line) = TollCollector::answer(event);
            return Some((
                GameApi::get_nickname_id(Some(collector.voice())),
                GameApi::get_nickname_id(Some(&line)),
                collector.gender(),
            ));
        }
        let mut voice = 0;
        if self.is_from_ship() {
            SpaceObjects::get_voice_id(sender, &mut voice);
        } else {
            properties.pick_voice(VoiceFlags::Scan, &mut voice);
        }
        let info = VoiceProperties::find_voice(voice)?;
        let (found, line) = GcsLineParts::get_line_variant_variant(self.line(), "-", voice);
        let gender = if info.has(VoiceFlags::Male) {
            Gender::Male
        } else {
            Gender::Female
        };
        found.then(|| (voice, GameApi::get_nickname_id(Some(&line)), gender))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call() -> Call {
        Call {
            hail: FactionHail::KeepOut,
            faction: ReputationGroupId { value: 1 },
            sender: ObjectId::none(),
            receiver: ObjectId::none(),
            line: 7,
            age: 0.0,
            repeat_in: None,
        }
    }

    #[test]
    fn only_a_dropped_hail_is_repeated() {
        let sender = ObjectId::none();
        assert!(call().after(7, sender, CommResult::Said).is_none());
        assert!(call().after(8, sender, CommResult::CutOff) == Some(call()));
        assert!(
            call()
                .after(7, sender, CommResult::CutOff)
                .is_some_and(|call| call.repeat_in.is_some())
        );
    }
    #[test]
    fn an_old_hail_is_given_up() {
        assert!(call().wait(29.0).is_some());
        assert!(call().wait(30.0).is_none());
        let thanks = Call {
            hail: FactionHail::Toll(TollEvent::Paid),
            ..call()
        };
        assert!(thanks.wait(10.0).is_none());
    }
}
