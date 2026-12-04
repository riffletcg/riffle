//! What a goldfish game is, whatever the game: one seat plays its deck out against an
//! opponent who does nothing, and the outcomes watched for are read off its history.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::choice::{Chooser, First, Seats};
use crate::language::Behaviour;
use crate::rng::Stream;
use crate::state::{Game, PlayerId, Rules, What};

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
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The opponent has been dealt at least this much damage in all.
    Damage(u32),
    /// The pilot has cast the card with this name.
    Cast(String),
    /// The pilot has played at least this many lands.
    Lands(u32),
}

/// Play one goldfish game of a game to its end: deal it, start it with the pilot deciding
/// for the first seat, and play the pilot's turns out.
pub fn goldfish(
    rules: &Rules,
    deck: &[Arc<Behaviour>],
    stream: Stream,
    setup: Setup,
    pilot: &mut dyn Chooser,
) -> Game {
    let mut game = (rules.goldfish)(deck, stream);
    let mut idle = First;
    (rules.start)(&mut game, &mut Seats(vec![&mut *pilot, &mut idle]));
    (rules.play_out)(&mut game, setup, pilot);
    game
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
