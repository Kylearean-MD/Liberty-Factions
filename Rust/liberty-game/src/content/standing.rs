//! Liberty-Factions: the five ways a faction can see the player.

use crate::common::Reputation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    Hostile,
    Unwelcome,
    Neutral,
    Partner,
    /// A partner who has joined. There is no way to join yet.
    Member,
}

impl Standing {
    /// The game shows a faction as unfriendly from here down.
    const UNWELCOME: f32 = -0.2;

    pub fn of(reputation: f32, joined: bool) -> Self {
        if reputation <= Reputation::HOSTILE_REPUTATION {
            Self::Hostile
        } else if reputation <= Self::UNWELCOME {
            Self::Unwelcome
        } else if reputation < Reputation::FRIENDLY_REPUTATION {
            Self::Neutral
        } else if joined {
            Self::Member
        } else {
            Self::Partner
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Hostile => "Hostile",
            Self::Unwelcome => "Unwelcome",
            Self::Neutral => "Neutral",
            Self::Partner => "Partner",
            Self::Member => "Member",
        }
    }
    /// The next better standing that reputation alone can reach, and where it starts.
    pub fn next(self) -> Option<(Self, f32)> {
        match self {
            Self::Hostile => Some((Self::Unwelcome, Reputation::HOSTILE_REPUTATION)),
            Self::Unwelcome => Some((Self::Neutral, Self::UNWELCOME)),
            Self::Neutral => Some((Self::Partner, Reputation::FRIENDLY_REPUTATION)),
            Self::Partner | Self::Member => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standings_follow_the_games_limits() {
        assert_eq!(Standing::of(-0.65, false), Standing::Hostile);
        assert_eq!(Standing::of(-0.6, false), Standing::Hostile);
        assert_eq!(Standing::of(-0.3, false), Standing::Unwelcome);
        assert_eq!(Standing::of(0.0, false), Standing::Neutral);
        assert_eq!(Standing::of(0.6, false), Standing::Partner);
    }
    #[test]
    fn a_member_who_falls_out_loses_the_standing() {
        assert_eq!(Standing::of(0.9, true), Standing::Member);
        assert_eq!(Standing::of(0.1, true), Standing::Neutral);
        assert_eq!(Standing::of(-0.9, true), Standing::Hostile);
    }
    #[test]
    fn each_step_up_leads_to_the_next() {
        for reputation in [-0.9, -0.4, 0.0] {
            let (next, from) = Standing::of(reputation, false)
                .next()
                .expect("A next step.");
            assert_eq!(Standing::of(from + 0.01, false), next);
        }
        assert_eq!(Standing::Partner.next(), None);
    }
}
