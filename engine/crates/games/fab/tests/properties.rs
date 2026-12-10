//! What must hold in every game of Flesh and Blood, whatever the players choose (see
//! `riffle_engine_testing::properties`): checked over whole games of two, three, and four
//! players, with heroes, weapons, equipment, and decks drawn at random from the behaviours in
//! the release.

use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::rng::Stream;
use riffle_engine::{Choice, Game, What, saturate};
use riffle_engine_fab::{Deck, GAME, new_game};
use riffle_engine_testing::properties::{self, Games, Table};
use riffle_engine_testing::release;

/// A turn of Flesh and Blood takes fewer decisions than one of Magic, so a game is given
/// twice the turns and the properties play fewer games, for about the same time.
const GAMES: Games = Games {
    set_up,
    commander: false,
    plays: |option| matches!(option, Choice::Cast { .. } | Choice::Activate { .. }),
    cases: 48,
    turns: 12,
    // A hero's life is never below zero.
    least_life: Some(0),
};

/// The cards in the release of any of these types, or of none of them with `except`.
fn cards(kinds: &[&str], except: bool) -> Vec<Arc<Behaviour>> {
    let all = release(GAME)
        .documents()
        .map(|document| &document.behaviour);
    let of = |card: &&Arc<Behaviour>| card.types.iter().any(|kind| kinds.contains(&kind.as_str()));
    all.filter(|card| of(card) != except).cloned().collect()
}

/// A hero, two of the weapons and equipment, and forty cards, each drawn at random from the
/// release.
fn deck(stream: &mut Stream) -> Deck {
    let mut pick =
        |from: &[Arc<Behaviour>]| Arc::clone(&from[stream.below(saturate(from.len())) as usize]);
    let arena = cards(&["weapon", "equipment"], false);
    let playable = cards(&["hero", "weapon", "equipment", "token"], true);
    Deck {
        hero: pick(&cards(&["hero"], false)),
        arena: (0..2).map(|_| pick(&arena)).collect(),
        cards: (0..40).map(|_| pick(&playable)).collect(),
    }
}

fn set_up(table: Table) -> Game {
    let decks: Vec<Deck> = (0..table.players)
        .map(|seat| deck(&mut Stream::picks(table.seed, 0, saturate(seat))))
        .collect();
    new_game(&decks, Stream::game(table.seed, 0))
}

#[test]
fn zones_conserve_cards() {
    properties::zones_conserve_cards(&GAMES);
}

#[test]
fn a_seeded_game_replays_identically() {
    properties::a_seeded_game_replays_identically(&GAMES);
}

#[test]
fn every_game_ends_within_its_bounds() {
    properties::every_game_ends_within_its_bounds(&GAMES);
}

#[test]
fn a_seat_sees_only_what_it_may() {
    properties::a_seat_sees_only_what_it_may(&GAMES);
}

#[test]
fn different_seeds_give_different_games() {
    properties::different_seeds_give_different_games(&GAMES);
}

#[test]
fn random_games_play_cards_and_deal_damage() {
    // The properties above say little if the random players only pass.
    let games = properties::sample(&GAMES, 24);
    let played = properties::happened(&games, |what| matches!(what, What::Cast(_)));
    let damaged = properties::happened(&games, |what| matches!(what, What::Damaged(_)));
    let lost = properties::happened(&games, |what| matches!(what, What::Lost));
    println!(
        "✓ In 24 games {played} cards were played, heroes were dealt damage {damaged} times, and \
         {lost} players lost."
    );
    assert!(played > 100, "{played} cards were played in 24 games");
    assert!(damaged > 24 && lost > 0);
}

#[test]
fn an_attack_that_leaves_the_arena_leaves_the_chain() {
    // Four players, at the seed where an ally that attacked on an earlier chain link was
    // destroyed while the chain was open and stayed on it.
    let table = Table {
        seed: 4_750_804_678_930_046_434,
        players: 4,
        commander: false,
    };
    properties::played(&GAMES, table, false);
}
