//! What must hold in every game of Magic, whatever the players choose (see
//! `riffle_engine_testing::properties`): checked over whole games between two, three, and
//! four players, some of them Commander games, with decks drawn at random from every
//! behaviour in the release.

use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::rng::Stream;
use riffle_engine::{Choice, Game, What, saturate};
use riffle_engine_mtg::{GAME, new_commander_game, new_game};
use riffle_engine_testing::properties::{self, Games, Table};
use riffle_engine_testing::release;

/// About ten seconds of the four properties in a debug build.
const GAMES: Games = Games {
    set_up,
    commander: true,
    plays: |option| matches!(option, Choice::PlayLand { .. } | Choice::Cast { .. }),
    cases: 56,
    turns: 6,
    least_life: None,
};

/// Every card in the release, those of a type given if any are.
fn cards(types: &[&str]) -> Vec<Arc<Behaviour>> {
    let all = release(GAME)
        .documents()
        .map(|document| &document.behaviour);
    let of = |card: &&Arc<Behaviour>| {
        types
            .iter()
            .all(|kind| card.types.iter().any(|held| held == kind))
    };
    all.filter(of).cloned().collect()
}

/// A deck of forty cards drawn from every behaviour in the release, about half of them
/// basic lands so that spells are cast.
fn deck(stream: &mut Stream) -> Vec<Arc<Behaviour>> {
    let all = cards(&[]);
    let lands: Vec<_> = all
        .iter()
        .filter(|card| card.supertypes.iter().any(|word| word == "basic"))
        .collect();
    let mut pick = |from: usize| stream.below(saturate(from)) as usize;
    let mut deck: Vec<_> = (0..22).map(|_| Arc::clone(&all[pick(all.len())])).collect();
    deck.extend((0..18).map(|_| Arc::clone(lands[pick(lands.len())])));
    deck
}

/// The game a table sets up. A Commander game's commanders are creatures of the release,
/// legendary ones where there are any.
fn set_up(table: Table) -> Game {
    let picks = (0..table.players).map(|seat| Stream::picks(table.seed, 0, saturate(seat)));
    let dealt = Stream::game(table.seed, 0);
    if !table.commander {
        let decks: Vec<_> = picks.map(|mut stream| deck(&mut stream)).collect();
        return new_game(&decks, dealt);
    }
    let creatures = cards(&["creature"]);
    let legends: Vec<_> = creatures
        .iter()
        .filter(|card| card.supertypes.iter().any(|word| word == "legendary"))
        .cloned()
        .collect();
    let leaders = if legends.is_empty() {
        creatures
    } else {
        legends
    };
    let decks: Vec<_> = picks
        .map(|mut stream| {
            let leader = &leaders[stream.below(saturate(leaders.len())) as usize];
            (vec![Arc::clone(leader)], deck(&mut stream))
        })
        .collect();
    new_commander_game(&decks, dealt)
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
fn random_games_cast_spells_and_answer_them() {
    // The properties above say little if the random players only pass.
    let games = properties::sample(&GAMES, 24);
    let cast = properties::happened(&games, |what| matches!(what, What::Cast(_)));
    let resolved = properties::happened(&games, |what| matches!(what, What::Resolved(_)));
    let lost = properties::happened(&games, |what| matches!(what, What::Lost));
    let deepest = games.iter().map(|played| played.deepest).max().unwrap_or(0);
    println!(
        "✓ In 24 games {cast} spells were cast, {resolved} spells and abilities resolved, {lost} \
         players lost, and the deepest stack held {deepest}."
    );
    assert!(cast > 100, "{cast} spells were cast in 24 games");
    assert!(resolved >= cast);
    assert!(deepest >= 2, "the deepest stack held {deepest}");
}
