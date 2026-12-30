//! Liberty-Factions: the people who answer at Liberty's toll lanes. They have recordings of their own, which the
//! client holds (`faction_voices.rs`).

use crate::common::Gender;
use crate::common::ReputationGroupId;
use crate::content::Influence;
use liberty_platform::Settings;
use std::cell::Cell;

thread_local! {
    /// How often the collectors have answered to each event.
    static ANSWERS: [Cell<usize>; 4] = const { [const { Cell::new(0) }; 4] };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TollEvent {
    Paid,
    Owed,
    Closed,
    /// The player paid off a debt.
    Settled,
}

impl TollEvent {
    pub const ALL: [Self; 4] = [Self::Paid, Self::Owed, Self::Closed, Self::Settled];

    fn line_count(self) -> usize {
        match self {
            Self::Paid | Self::Owed => 3,
            Self::Closed | Self::Settled => 2,
        }
    }
    fn line(self, number: usize) -> String {
        let name = match self {
            Self::Paid => "paid",
            Self::Owed => "owed",
            Self::Closed => "closed",
            Self::Settled => "settled",
        };
        format!("lf_toll_{name}_{number:02}")
    }
    /// The names of the lines that each collector has for the event.
    pub fn lines(self) -> impl Iterator<Item = String> {
        (1..=self.line_count()).map(move |number| self.line(number))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TollCollector {
    Walt,
    Dolores,
}

impl TollCollector {
    pub const ALL: [Self; 2] = [Self::Walt, Self::Dolores];

    pub fn voice(self) -> &'static str {
        match self {
            Self::Walt => "lf_walt",
            Self::Dolores => "lf_dolores",
        }
    }
    pub fn gender(self) -> Gender {
        match self {
            Self::Walt => Gender::Male,
            Self::Dolores => Gender::Female,
        }
    }
    /// Whether the faction's lanes have collectors. They sound American, so the other houses need their own.
    pub fn works_for(faction: ReputationGroupId) -> bool {
        Settings::flag(Influence::SECTION, "toll_voices", true)
            && Influence::faction_name(faction).starts_with("li_")
    }
    /// Who answers next, and with which line. The two take turns.
    pub fn answer(event: TollEvent) -> (Self, String) {
        let turn = ANSWERS.with(|answers| {
            let answers = &answers[event as usize];
            answers.replace(answers.get().wrapping_add(1))
        });
        let collector = Self::ALL[turn % Self::ALL.len()];
        let line = turn / Self::ALL.len() % event.line_count() + 1;
        (collector, event.line(line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collectors_take_turns_and_use_every_line() {
        let answers: Vec<_> = (0..5)
            .map(|_| TollCollector::answer(TollEvent::Closed))
            .collect();
        let expected = [
            (TollCollector::Walt, "lf_toll_closed_01"),
            (TollCollector::Dolores, "lf_toll_closed_01"),
            (TollCollector::Walt, "lf_toll_closed_02"),
            (TollCollector::Dolores, "lf_toll_closed_02"),
            (TollCollector::Walt, "lf_toll_closed_01"),
        ];
        assert_eq!(answers, expected.map(|(who, line)| (who, line.to_string())));
    }
}
