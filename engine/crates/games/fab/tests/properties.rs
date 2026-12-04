//! What must hold in every game of Flesh and Blood, whatever the players choose: checked
//! over whole games of two, three, and four players who choose at random among the options
//! the engine offers, with heroes, weapons, equipment, and decks drawn at random from the
//! behaviours in the release.
//!
//! Each property is one test that plays many games and prints a sentence for what it
//! checked. `PROPTEST_CASES` sets how many games each plays. When a game breaks a property,
//! proptest looks for the smallest game that still does and the test prints it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use proptest::prelude::*;
use proptest::test_runner::{Config, TestError, TestRunner};
use riffle_engine::language::Behaviour;
use riffle_engine::library::Library;
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, PlayerId, Random, What};
use riffle_engine_fab::{Deck, new_game, play, start};

/// The games each property plays unless `PROPTEST_CASES` says otherwise.
const CASES: u32 = 48;

/// The turns each player takes at most. A game that is not over by then stops there.
const TURNS: u32 = 12;

/// The decisions a game may take before it is held to loop for ever, far above what a game
/// of this many turns asks.
const DECISIONS: u32 = 50_000;

fn cards() -> &'static [Arc<Behaviour>] {
    static CARDS: OnceLock<Vec<Arc<Behaviour>>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/fab");
        let library = Library::read(&folder).expect("the behaviours release reads");
        library
            .documents()
            .map(|document| Arc::clone(&document.behaviour))
            .collect()
    })
}

fn of(kinds: &[&str]) -> Vec<&'static Arc<Behaviour>> {
    let wanted = |card: &&Arc<Behaviour>| card.types.iter().any(|kind| kinds.contains(&&**kind));
    cards().iter().filter(wanted).collect()
}

/// A hero, some of the weapons and equipment, and forty cards, each drawn at random from
/// the release.
fn deck(stream: &mut Stream) -> Deck {
    let mut pick =
        |from: &[&Arc<Behaviour>]| Arc::clone(from[stream.below(from.len() as u32) as usize]);
    let heroes = of(&["hero"]);
    let arena = of(&["weapon", "equipment"]);
    let playable: Vec<_> = cards()
        .iter()
        .filter(|card| {
            of(&["hero", "weapon", "equipment", "token"])
                .iter()
                .all(|other| !Arc::ptr_eq(card, other))
        })
        .collect();
    Deck {
        hero: pick(&heroes),
        arena: (0..2).map(|_| pick(&arena)).collect(),
        cards: (0..40).map(|_| pick(&playable)).collect(),
    }
}

/// The game a seed sets up, of two to four players, its decks dealt and nothing yet
/// shuffled or drawn.
fn set_up(seed: u64) -> Game {
    let mut stream = Stream::new(seed, Use::Replicates, 0);
    let players = 2 + stream.below(3) as usize;
    let decks: Vec<Deck> = (0..players).map(|_| deck(&mut stream)).collect();
    new_game(&decks, Stream::new(seed, Use::Games, 0))
}

/// Chooses at random, leaning three to one towards playing a card or activating an ability
/// when it may, so that games have attacks in them; and at every decision checks the game.
struct Watching {
    random: Random,
    /// Who owned each card as the game was set up.
    owners: BTreeMap<u32, PlayerId>,
    stack: Vec<ObjectId>,
    /// Every decision and the place of the option chosen.
    trace: Vec<(Decision, usize)>,
    /// Whether each decision's seat is checked to see only what it may.
    hiding: bool,
    /// Decisions at which a game dealt again from what the seat cannot see put some card in
    /// another hidden place.
    redealt: u32,
}

impl Watching {
    fn new(game: &Game, seed: u64, hiding: bool) -> Self {
        let cards = game
            .objects()
            .filter_map(|object| Some((object.card?, object.owner)));
        Self {
            random: Random(Stream::new(seed, Use::Games, 1)),
            owners: cards.collect(),
            stack: Vec::new(),
            trace: Vec::new(),
            hiding,
            redealt: 0,
        }
    }

    /// Every card is in exactly one zone and is still its owner's, or has left the game with
    /// an owner who has lost, no token or copy is a card, and every card on the combat chain
    /// is in the arena.
    fn conserves(&self, game: &Game) -> Result<(), String> {
        game.check()?;
        let mut held: BTreeMap<u32, PlayerId> = BTreeMap::new();
        for object in game.objects() {
            let copy = object
                .spell
                .as_ref()
                .is_some_and(|spell| spell.copy || spell.ability.is_some());
            match object.card {
                Some(card) if object.token || copy => {
                    return Err(format!(
                        "{:?} is a token or a copy and is card {card}",
                        object.id
                    ));
                }
                Some(card) => drop(held.insert(card, object.owner)),
                None => {}
            }
        }
        for card in &game.left {
            let owner = self.owners.get(card).copied();
            if owner.is_none_or(|owner| !game.players[owner].lost) {
                return Err(format!("card {card} left the game and its owner did not"));
            }
            held.insert(*card, owner.unwrap_or_default());
        }
        if held != self.owners {
            return Err("a card is missing, was made, or has changed owner".to_owned());
        }
        if let Some(id) = game.chain.iter().find(|id| !game.battlefield.contains(id)) {
            return Err(format!(
                "{id:?} is on the combat chain and not in the arena"
            ));
        }
        Ok(())
    }

    /// The seat sees the same game as in one that differs from it only in the cards the
    /// seat cannot see: the other players' hands, arsenals, and face-down banished cards,
    /// and the order of every deck.
    fn hides(&mut self, game: &Game, seat: PlayerId) -> Result<(), String> {
        let mut stream = Stream::new(self.trace.len() as u64, Use::Replicates, 9);
        let other = game.sample(seat, &mut stream);
        other.check()?;
        if other.view(seat) != game.view(seat) {
            return Err(format!("seat {seat} sees a hidden card"));
        }
        let hidden = |game: &Game| {
            let places = game.players.iter().enumerate().flat_map(|(owner, player)| {
                let theirs = player.hand.iter().chain(&player.arsenal);
                player
                    .library
                    .iter()
                    .chain(theirs.filter(move |_| owner != seat))
            });
            places
                .map(|id| game.object(*id).map(|object| object.printed.name.clone()))
                .collect::<Vec<_>>()
        };
        self.redealt += u32::from(hidden(&other) != hidden(game));
        Ok(())
    }
}

impl Chooser for Watching {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        if let Err(problem) = self.conserves(game) {
            panic!("at a decision about {:?}: {problem}", decision.asked);
        }
        if self.hiding
            && let Err(problem) = self.hides(game, decision.player)
        {
            panic!("at a decision about {:?}: {problem}", decision.asked);
        }
        // The stack keeps its order: what is still there of what was there at the last
        // decision is at the bottom, in the same order, and whatever is new is above it.
        let stayed: Vec<ObjectId> = self
            .stack
            .iter()
            .copied()
            .filter(|id| game.stack.contains(id))
            .collect();
        assert!(
            game.stack.starts_with(&stayed),
            "the stack was {:?} and is {:?}",
            self.stack,
            game.stack
        );
        self.stack.clone_from(&game.stack);
        assert!(
            self.trace.len() < DECISIONS as usize,
            "the game took more than {DECISIONS} decisions"
        );
        let plays =
            |option: &Choice| matches!(option, Choice::Cast { .. } | Choice::Activate { .. });
        let cards: Vec<usize> = (0..decision.options.len())
            .filter(|at| plays(&decision.options[*at]))
            .collect();
        let leans = self.random.0.below(4) > 0;
        let chosen = match decision.asked {
            Asked::Priority if leans && !cards.is_empty() => {
                cards[self.random.0.below(cards.len() as u32) as usize]
            }
            _ => self.random.choose(game, decision),
        };
        self.trace.push((decision.clone(), chosen));
        chosen
    }
}

/// A game played to its end, or to the turn limit.
struct Played {
    game: Game,
    players: Watching,
}

/// Play a seed's game: shuffle, draw up to each hero's intellect, and take turns in order
/// until the game is over or each player has had the turns allowed.
fn played(seed: u64, hiding: bool) -> Played {
    let mut game = set_up(seed);
    let mut players = Watching::new(&game, seed, hiding);
    start(&mut game, &mut players);
    let turns = TURNS * game.players.len() as u32;
    play(&mut game, &mut players, turns);
    if let Err(problem) = players.conserves(&game) {
        panic!("at the game's end: {problem}");
    }
    Played { game, players }
}

/// What a property's games came to, for the sentence it prints.
#[derive(Default)]
struct Tally {
    games: u32,
    decisions: u32,
    most: u32,
    won: u32,
    drawn: u32,
    unfinished: u32,
    redealt: u32,
}

impl Tally {
    fn add(&mut self, played: &Played) {
        let decisions = played.players.trace.len() as u32;
        let game = &played.game;
        self.games += 1;
        self.decisions += decisions;
        self.most = self.most.max(decisions);
        self.won += u32::from(game.winner().is_some());
        self.drawn += u32::from(game.drawn);
        self.unfinished += u32::from(!game.over());
        self.redealt += played.players.redealt;
    }
}

/// Play the property's games, print what was checked, and fail with the smallest game
/// found that breaks the property.
fn holds(
    name: &str,
    property: impl Fn(u64, &mut Tally) -> Result<(), TestCaseError>,
    said: impl Fn(&Tally) -> String,
) {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(CASES);
    let config = Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    };
    let tally = RefCell::new(Tally::default());
    let outcome = TestRunner::new(config).run(&any::<u64>(), |seed| {
        property(seed, &mut tally.borrow_mut())
    });
    match outcome {
        Ok(()) => println!("✓ {}", said(&tally.borrow())),
        Err(TestError::Fail(reason, seed)) => {
            println!("✗ {name}: {reason}; the smallest game found has seed {seed}");
            panic!("{name} does not hold");
        }
        Err(error) => panic!("{name}: {error}"),
    }
}

#[test]
fn zones_conserve_cards() {
    holds(
        "zones conserve cards",
        |seed, tally| {
            tally.add(&played(seed, false));
            Ok(())
        },
        |tally| {
            format!(
                "At each of {} decisions in {} games, every card a player started with was in \
                 exactly one zone, or out of the game with an owner who had lost, no token or copy \
                 was a card, and the combat chain was in the arena.",
                tally.decisions, tally.games
            )
        },
    );
}

#[test]
fn a_seeded_game_replays_identically() {
    holds(
        "a seeded game replays identically",
        |seed, tally| {
            let (first, second) = (played(seed, false), played(seed, false));
            prop_assert!(
                first.players.trace == second.players.trace,
                "the decisions differ"
            );
            prop_assert_eq!(&first.game.history, &second.game.history);
            prop_assert_eq!(format!("{:?}", first.game), format!("{:?}", second.game));
            tally.add(&first);
            Ok(())
        },
        |tally| {
            format!(
                "{} games played twice from the same seed and decks put the same {} decisions with \
                 the same options, took the same choices, and ended in the same state.",
                tally.games, tally.decisions
            )
        },
    );
}

#[test]
fn every_game_ends_within_its_bounds() {
    holds(
        "every game ends within its bounds",
        |seed, tally| {
            let played = played(seed, false);
            let game = &played.game;
            let over = game.over() || game.turn >= TURNS * 2;
            prop_assert!(
                over,
                "the game stopped on turn {} without ending",
                game.turn
            );
            let ended = game.winner().is_some() || game.drawn;
            prop_assert!(!game.over() || ended, "no one won and it is no draw");
            let noted = game
                .history
                .iter()
                .any(|happened| happened.what == What::Drew);
            prop_assert_eq!(noted, game.drawn);
            for player in &game.players {
                prop_assert!(player.life >= 0, "a hero's life is {}", player.life);
            }
            tally.add(&played);
            Ok(())
        },
        |tally| {
            format!(
                "{} games each ended within {DECISIONS} decisions, the longest after {}, with no \
                 hero's life below zero: {} were won, {} were drawn, and {} reached the limit of \
                 {TURNS} turns a player.",
                tally.games, tally.most, tally.won, tally.drawn, tally.unfinished
            )
        },
    );
}

#[test]
fn a_seat_sees_only_what_it_may() {
    holds(
        "a seat sees only what it may",
        |seed, tally| {
            let played = played(seed, true);
            for seat in 0..played.game.players.len() {
                let view = played.game.view(seat);
                let own = &view.players[seat];
                let others = view
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| *at != seat);
                for (_, other) in others {
                    prop_assert!(other.cards.is_none() && other.arsenal_cards.is_none());
                }
                prop_assert_eq!(own.cards.as_ref().map(Vec::len), Some(own.hand));
                let arsenal = own.arsenal_cards.as_ref().map_or(0, Vec::len);
                prop_assert_eq!(arsenal, own.arsenal);
            }
            tally.add(&played);
            Ok(())
        },
        |tally| {
            format!(
                "At each of {} decisions in {} games, the deciding seat saw the same game as in one \
                 dealt again with the other players' hands, arsenals, and face-down banished cards \
                 and every deck in another order, which put a card somewhere else at {} of them; no \
                 seat saw another's hand or arsenal.",
                tally.decisions, tally.games, tally.redealt
            )
        },
    );
}

#[test]
fn random_games_play_cards_and_deal_damage() {
    // The properties above say little if the random players only pass.
    let games: Vec<Played> = (0..24).map(|seed| played(seed, false)).collect();
    let count = |wanted: fn(&What) -> bool| {
        let history = games.iter().flat_map(|played| &played.game.history);
        history.filter(|happened| wanted(&happened.what)).count()
    };
    let played = count(|what| matches!(what, What::Cast(_)));
    let damaged = count(|what| matches!(what, What::Damaged(_)));
    let lost = count(|what| matches!(what, What::Lost));
    println!(
        "✓ In 24 games {played} cards were played, heroes were dealt damage {damaged} times, and \
         {lost} players lost."
    );
    assert!(played > 100, "{played} cards were played in 24 games");
    assert!(damaged > 24 && lost > 0);
}
