//! Whole games of Flesh and Blood: the goldfish pilot playing a deck out, and the `random`
//! and `search` policies playing each other.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use riffle_engine::goldfish::{Outcome, PILOT, Setup, first_turn};
use riffle_engine::library::Library;
use riffle_engine::policy::{Search, Uniform};
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Chooser, Game, Seats};
use riffle_engine_fab::{Deck, Strike, goldfish, new_game, play, start};

fn library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/fab");
        Library::read(&folder).expect("the behaviours release reads")
    })
}

/// A 40-card deck for a hero with a Training Blade and a Plated Gauntlet.
fn deck(hero: &str) -> Deck {
    let library = library();
    let card = |item: &str| Arc::clone(&library.get(item).expect("a behaviour").behaviour);
    let listed = [
        ("ember-strike-red", 6),
        ("ember-strike-yellow", 6),
        ("ember-strike-blue", 6),
        ("quick-jab-red", 4),
        ("heavy-blow-red", 4),
        ("steady-guard-blue", 4),
        ("sharpen-yellow", 2),
        ("second-wind-blue", 2),
        ("kindle-yellow", 2),
        ("flick-blue", 4),
    ];
    let cards = listed
        .iter()
        .flat_map(|(item, count)| std::iter::repeat_n(card(item), *count))
        .collect();
    Deck {
        hero: card(hero),
        arena: vec![card("training-blade"), card("plated-gauntlet")],
        cards,
    }
}

const GAMES: u64 = 2_000;
const TURNS: u32 = 8;

#[test]
fn the_goldfish_pilot_plays_a_deck_out_the_same_way_from_the_same_seed() {
    let deck = deck("aria-edge-of-dawn");
    let setup = Setup {
        turns: TURNS,
        on_the_play: true,
    };
    let play = |game: u64| goldfish(&deck, Stream::new(7, Use::Games, game), setup, &mut Strike);
    let (once, again) = (play(0), play(0));
    println!("✓ the same seed gives the same game, decision for decision");
    assert_eq!(once.history, again.history);

    let mut by_turn = vec![0u64; TURNS as usize + 1];
    let mut dealt = 0u64;
    for game in 0..GAMES {
        let played = play(game);
        dealt += played
            .history
            .iter()
            .filter(|happened| happened.player != PILOT)
            .map(|happened| match happened.what {
                riffle_engine::What::Damaged(amount) => u64::from(amount),
                _ => 0,
            })
            .sum::<u64>();
        if let Some(turn) = first_turn(&played, &Outcome::Damage(40)) {
            by_turn[turn as usize] += 1;
        }
    }
    let mut reached = 0;
    for (turn, count) in by_turn.iter().enumerate().skip(1) {
        reached += count;
        println!("  40 damage dealt by turn {turn}: {reached} of {GAMES} games");
    }
    println!(
        "✓ the pilot dealt {} damage a game on average over {TURNS} turns",
        dealt / GAMES
    );
    assert!(dealt > 0, "the pilot dealt no damage");
    assert!(reached > 0, "no game reached 40 damage in {TURNS} turns");
}

/// Play a game between two seats from a seed, and return it.
fn game(seed: u64, seats: [&mut dyn Chooser; 2], turns: u32) -> Game {
    let decks = [deck("brisk-recruit"), deck("brisk-recruit")];
    let mut game = new_game(&decks, Stream::new(seed, Use::Games, 0));
    let mut seats = Seats(seats.into());
    start(&mut game, &mut seats);
    play(&mut game, &mut seats, turns);
    game
}

#[test]
fn random_seats_play_whole_games_to_an_end() {
    let mut ended = 0;
    for seed in 0..40 {
        let (mut first, mut second) = (Uniform::new(seed, 0), Uniform::new(seed, 1));
        let played = game(seed, [&mut first, &mut second], 60);
        played
            .check()
            .expect("the game is in a state the rules allow");
        ended += u32::from(played.over());
    }
    println!("✓ {ended} of 40 games between random seats ended within 60 turns");
    assert!(ended > 0);
}

#[test]
fn search_plays_a_whole_game_against_random() {
    let (mut search, mut random) = (Search::new(3, 0, 4, 20), Uniform::new(3, 1));
    let played = game(3, [&mut search, &mut random], 20);
    played
        .check()
        .expect("the game is in a state the rules allow");
    println!(
        "✓ a game of search against random ended on turn {}, won by {:?}",
        played.turn,
        played.winner()
    );
}

/// The search policy's strength: with 16 playouts a decision, each played out for up to 60
/// turns, it should win at least three games in four against a seat that chooses at
/// random. It takes about 20 seconds in a release build: `cargo test --release -p
/// riffle-engine-fab --test games -- --ignored`.
#[test]
#[ignore = "slow outside a release build"]
fn search_beats_random() {
    const PLAYED: u64 = 24;
    let mut won = 0;
    for seed in 0..PLAYED {
        let seat = (seed % 2) as usize;
        let mut search = Search::new(seed, seat, 16, 60);
        let mut random = Uniform::new(seed, 1 - seat);
        let seats: [&mut dyn Chooser; 2] = if seat == 0 {
            [&mut search, &mut random]
        } else {
            [&mut random, &mut search]
        };
        won += u64::from(game(seed, seats, 60).winner() == Some(seat));
    }
    println!("✓ search won {won} of {PLAYED} games against random");
    assert!(won * 4 >= PLAYED * 3, "search won only {won} of {PLAYED}");
}
