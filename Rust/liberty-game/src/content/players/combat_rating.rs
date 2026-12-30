//! Liberty-Factions: how dangerous a player's record makes them look.
//!
//! The game sizes a player up by net worth. This replaces that number, in single player, with a rating on the same
//! scale as the NPC ships' levels (1 to 25) that only kills raise.
//!
//! A pilot flees when the hostile strength around it is too large a part of the total. Patrols and defenders never
//! do in the original game, so a player who is part of that threat gets a lower limit from the ambient ships.
//!
//! The character's level, which opens equipment and missions, still follows net worth.

use crate::content::Influence;
use crate::server::GameApi;
use liberty_platform::Settings;

pub struct CombatRating;

impl CombatRating {
    pub const START: f32 = 1.0;
    pub const MAX: f32 = 40.0;
    /// What a kill of the player's own rating is worth.
    const EVEN_GAIN: f32 = 0.1;
    /// The most one kill can be worth.
    const MAX_GAIN: f32 = 0.3;
    /// A kill is worth half as much for every this many levels below the player's rating.
    const HALVING_LEVELS: f32 = 2.0;

    /// Unless `flee_above` is set.
    const FLEE_ABOVE: f64 = 0.7;

    pub fn is_enabled() -> bool {
        Influence::is_enabled()
            && Settings::flag(Influence::SECTION, "combat_rating", true)
            && GameApi::single_player()
    }
    /// The threat above which an ambient ship flees from a player, unless its pilot has less nerve already.
    pub fn flee_cutoff(usual: f32) -> f32 {
        if !Self::is_enabled() {
            return usual;
        }
        usual.min(Settings::number(Influence::SECTION, "flee_above", Self::FLEE_ABOVE) as f32)
    }
    /// The rating after destroying a ship of this level.
    pub fn after_kill(rating: f32, level: i32) -> f32 {
        let gain = Self::EVEN_GAIN * ((level as f32 - rating) / Self::HALVING_LEVELS).exp2();
        (rating + gain.min(Self::MAX_GAIN)).clamp(Self::START, Self::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(rating: f32, level: i32, kills: i32) -> f32 {
        (0..kills).fold(rating, |rating, _| CombatRating::after_kill(rating, level))
    }

    #[test]
    fn an_even_kill_is_a_tenth_of_a_level() {
        assert!((CombatRating::after_kill(8.0, 8) - 8.1).abs() < 1e-5);
    }
    #[test]
    fn harder_kills_are_worth_more_up_to_a_limit() {
        let easy = CombatRating::after_kill(8.0, 4) - 8.0;
        let hard = CombatRating::after_kill(8.0, 10) - 8.0;
        let capital = CombatRating::after_kill(8.0, 25) - 8.0;
        assert!((easy - 0.025).abs() < 1e-5);
        assert!((hard - 0.2).abs() < 1e-5);
        assert!((capital - 0.3).abs() < 1e-5);
    }
    #[test]
    fn farming_weak_ships_stalls() {
        let hundred = after(1.0, 2, 100);
        let thousand = after(1.0, 2, 1000);
        assert!((5.5..7.0).contains(&hundred), "{hundred}");
        assert!((11.5..13.0).contains(&thousand), "{thousand}");
        assert!(after(1.0, 12, 100) > hundred + 5.0);
    }
    #[test]
    fn the_rating_stays_in_range() {
        assert_eq!(
            CombatRating::after_kill(CombatRating::MAX, 25),
            CombatRating::MAX
        );
        assert!(CombatRating::after_kill(0.0, 1) >= CombatRating::START);
    }
}
