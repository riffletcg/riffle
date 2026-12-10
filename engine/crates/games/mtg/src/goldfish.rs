//! Goldfish games: one player plays a deck out against an opponent who does nothing.
//!
//! The opponent has no cards and takes no turns, so turn N is the pilot's Nth turn. The
//! game ends after a set number of turns, or sooner if the opponent's life is gone or the
//! pilot draws from an empty library.

use std::sync::Arc;

use riffle_engine::goldfish::Setup;
use riffle_engine::language::Behaviour;
use riffle_engine::rng::Stream;
use riffle_engine::{Chooser, Game};

use crate::{RULES, restart, turn};

/// Play one goldfish game to its end: shuffle, draw an opening hand, take mulligans as
/// the pilot chooses, and play the turns out.
pub fn goldfish(
    deck: &[Arc<Behaviour>],
    stream: Stream,
    setup: Setup,
    pilot: &mut dyn Chooser,
) -> Game {
    riffle_engine::goldfish::goldfish(&RULES, deck, &[], stream, setup, pilot)
}

/// Play the pilot's turns in a game whose opening hands have been dealt. On the play, the
/// pilot skips its first turn's draw, and in a game the pilot restarted, the first turn's
/// draw of the new game.
pub fn play_out(game: &mut Game, setup: Setup, pilot: &mut dyn Chooser) {
    riffle_engine::goldfish::play_out(game, setup, pilot, |game, seats, first| {
        let skip_draw = restart(game, seats).unwrap_or(setup.on_the_play && first);
        turn(game, seats, skip_draw);
    });
}
