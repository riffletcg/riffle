//! What a goldfish game is, whatever the game: one seat plays its deck out against an
//! opponent who does nothing, and the outcomes watched for are read off its history. Beside
//! it is what every game's goldfish pilot shares: choosing the option that scores best, and
//! scoring a target.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::choice::{Choice, Chooser, First, Seats};
use crate::language::Behaviour;
use crate::rng::Stream;
use crate::state::{Game, PlayerId, Rules, Target, What};

/// The pilot's seat in a goldfish game.
pub const PILOT: PlayerId = 0;

/// How a goldfish game is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The turns the pilot takes.
    pub turns: u32,
    /// Whether the pilot goes first; in Magic it then skips the first turn's draw.
    pub on_the_play: bool,
}

/// Something that can be watched for in a goldfish game.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The opponent has been dealt at least this much damage in all.
    Damage(u32),
    /// The pilot has cast the card with this name.
    Cast(#[cfg_attr(feature = "schema", schemars(length(min = 1)))] String),
    /// The pilot has played at least this many lands.
    Lands(u32),
}

impl Outcome {
    /// What kind of outcome it is, as a definition names it.
    pub fn kind(&self) -> &'static str {
        match self {
            Outcome::Damage(_) => "damage",
            Outcome::Cast(_) => "cast",
            Outcome::Lands(_) => "lands",
        }
    }
}

/// Play one goldfish game of a game to its end: deal it, with the pilot's sideboard, start
/// it with the pilot deciding for the first seat, and play the pilot's turns out.
pub fn goldfish(
    rules: &Rules,
    deck: &[Arc<Behaviour>],
    sideboard: &[Arc<Behaviour>],
    stream: Stream,
    setup: Setup,
    pilot: &mut dyn Chooser,
) -> Game {
    let mut game = (rules.goldfish)(deck, stream);
    game.deal_sideboard(PILOT, sideboard);
    let mut idle = First;
    (rules.start)(&mut game, &mut Seats(vec![&mut *pilot, &mut idle]));
    (rules.play_out)(&mut game, setup, pilot);
    game
}

/// Play the pilot's turns of a started goldfish game, the opponent taking the first option
/// whenever it is asked. `turn` plays one turn of the game's own, and is told whether it is
/// the pilot's first; given a game an effect has restarted, it starts the new game first.
/// Every turn the pilot plays counts towards the setup's turns, before a restart and after.
pub fn play_out(
    game: &mut Game,
    setup: Setup,
    pilot: &mut dyn Chooser,
    mut turn: impl FnMut(&mut Game, &mut dyn Chooser, bool),
) {
    let mut idle = First;
    let mut seats = Seats(vec![pilot, &mut idle]);
    for number in 1..=setup.turns {
        if game.restarting().is_some() || !game.over() {
            game.set_turn(PILOT, game.turn);
            turn(game, &mut seats, number == 1);
        }
    }
}

/// The place of the first option with the highest score, among those that have one.
pub fn best<T: Ord>(options: &[Choice], score: impl Fn(&Choice) -> Option<T>) -> Option<usize> {
    let scored = options
        .iter()
        .enumerate()
        .filter_map(|(place, option)| Some((score(option)?, place)));
    scored
        .max_by(|(left, at), (right, other)| left.cmp(right).then(other.cmp(at)))
        .map(|(_, place)| place)
}

/// How much a pilot wants a target: an opponent most, then something an opponent controls,
/// then anything else. `None` for an option that is not a target.
pub fn target_score(game: &Game, me: PlayerId, option: &Choice) -> Option<u32> {
    match option {
        Choice::Target(Target::Player(player)) => Some(if *player == me { 0 } else { 2 }),
        Choice::Target(Target::Object(id)) => {
            let theirs = game.chars(*id).is_some_and(|chars| chars.controller != me);
            Some(u32::from(theirs))
        }
        _ => None,
    }
}

/// The first turn by whose end an outcome had happened, or `None` if it never did.
pub fn first_turn(game: &Game, outcome: &Outcome) -> Option<u32> {
    let mut count = 0;
    for happened in &game.history {
        let mine = happened.player == PILOT;
        let reached = match (&happened.what, outcome) {
            (What::Damaged(amount), Outcome::Damage(wanted)) if !mine => {
                count += amount;
                count >= *wanted
            }
            (What::PlayedLand(_), Outcome::Lands(wanted)) if mine => {
                count += 1;
                count >= *wanted
            }
            (What::Cast(name), Outcome::Cast(wanted)) => mine && name == wanted,
            _ => false,
        };
        if reached {
            return Some(happened.turn);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_option_is_the_first_of_the_highest_scores_and_scores_compare_in_order() {
        let options = [Choice::Pass, Choice::Keep, Choice::Mulligan, Choice::No];
        let score = |option: &Choice| match option {
            Choice::Pass => None,
            Choice::Keep | Choice::No => Some((false, 200)),
            _ => Some((true, 1)),
        };
        assert_eq!(best(&options, score), Some(2));
        assert_eq!(
            best(&options, |option| (*option != Choice::Pass).then_some(0)),
            Some(1)
        );
        assert_eq!(best(&options, |_| None::<u32>), None);
    }
}
