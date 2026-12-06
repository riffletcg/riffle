//! Goldfish games: one player plays a deck out against an opponent who does nothing.
//!
//! The opponent has a copy of the pilot's hero and nothing else, takes no turns, and
//! defends with nothing, so turn N is the pilot's Nth turn. The game ends after a set
//! number of turns, or sooner if the opponent's life is gone.

use std::sync::Arc;

use riffle_engine::goldfish::{PILOT, Setup};
use riffle_engine::language::Behaviour;
use riffle_engine::rng::Stream;
use riffle_engine::{Chooser, First, Game, Seats};

use crate::{Deck, RULES, deal, turn};

/// Play one goldfish game to its end: shuffle, draw up to the hero's intellect, and play
/// the turns out.
pub fn goldfish(deck: &Deck, stream: Stream, setup: Setup, pilot: &mut dyn Chooser) -> Game {
    let cards: Vec<Arc<Behaviour>> = std::iter::once(&deck.hero)
        .chain(&deck.arena)
        .chain(&deck.cards)
        .cloned()
        .collect();
    riffle_engine::goldfish::goldfish(&RULES, &cards, stream, setup, pilot)
}

/// A goldfish game not yet started from the pilot's cards as one list, as [`deal`] reads
/// them: the opponent has a copy of the pilot's hero and nothing else.
pub fn goldfish_game(cards: &[Arc<Behaviour>], stream: Stream) -> Game {
    let hero = cards
        .iter()
        .filter(|card| card.types.iter().any(|kind| kind == "hero"))
        .take(1)
        .cloned()
        .collect();
    deal(&[cards.to_vec(), hero], stream)
}

/// Play the pilot's turns in a game whose start-of-game procedure is done.
pub fn play_out(game: &mut Game, setup: Setup, pilot: &mut dyn Chooser) {
    let mut idle = First;
    let mut seats = Seats(vec![pilot, &mut idle]);
    for _ in 0..setup.turns {
        if !game.over() {
            game.active = PILOT;
            turn(game, &mut seats);
        }
    }
}
