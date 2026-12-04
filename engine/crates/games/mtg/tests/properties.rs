//! What must hold in every game, whatever the players choose: checked over whole games
//! between two, three, and four players, some of them Commander games, who choose at random
//! among the options the engine offers, with decks drawn at random from every behaviour in
//! the release.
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
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, PlayerId, Random, What};
use riffle_engine_mtg::{Library, new_commander_game, new_game, play, start};

/// The games each property plays unless `PROPTEST_CASES` says otherwise: about ten seconds
/// of all four in a debug build.
const CASES: u32 = 56;

/// The turns each player takes at most. A game that is not over by then stops there.
const TURNS: u32 = 6;

/// The decisions a game may take before it is held to loop for ever. In 2,000 random games
/// the longest took 258. The engine lets the players act 300 times in one step, each action
/// asking a few questions, so a step may take a few thousand: this leaves room for several
/// such steps and none for a loop that asks questions without end.
const DECISIONS: u32 = 50_000;

fn cards() -> &'static [Arc<Behaviour>] {
    static CARDS: OnceLock<Vec<Arc<Behaviour>>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/mtg");
        let library = Library::read(&folder).expect("the behaviours release reads");
        library
            .documents()
            .map(|document| Arc::clone(&document.behaviour))
            .collect()
    })
}

/// One game to play: the seed its decks, its shuffles, and its players' choices come from,
/// how many play, and whether it is a Commander game.
#[derive(Clone, Copy, Debug)]
struct Table {
    seed: u64,
    players: usize,
    commander: bool,
}

fn tables() -> impl Strategy<Value = Table> {
    (any::<u64>(), 2..=4usize, any::<bool>()).prop_map(|(seed, players, commander)| Table {
        seed,
        players,
        commander,
    })
}

/// A deck of forty cards drawn from every behaviour in the release, about half of them
/// basic lands so that spells are cast.
fn deck(stream: &mut Stream) -> Vec<Arc<Behaviour>> {
    let all = cards();
    let lands: Vec<&Arc<Behaviour>> = all
        .iter()
        .filter(|card| card.supertypes.iter().any(|word| word == "basic"))
        .collect();
    let mut pick = |from: usize| stream.below(from as u32) as usize;
    let mut deck: Vec<_> = (0..22).map(|_| Arc::clone(&all[pick(all.len())])).collect();
    deck.extend((0..18).map(|_| Arc::clone(lands[pick(lands.len())])));
    deck
}

/// The game a table sets up, its decks dealt and nothing yet shuffled or drawn. A Commander
/// game's commanders are creatures of the release, legendary ones where there are any.
fn set_up(table: Table) -> Game {
    let mut stream = Stream::new(table.seed, Use::Replicates, 0);
    let games = Stream::new(table.seed, Use::Games, 0);
    if !table.commander {
        let decks: Vec<_> = (0..table.players).map(|_| deck(&mut stream)).collect();
        return new_game(&decks, games);
    }
    let creatures: Vec<&Arc<Behaviour>> = cards()
        .iter()
        .filter(|card| card.types.iter().any(|kind| kind == "creature"))
        .collect();
    let legends: Vec<&Arc<Behaviour>> = creatures
        .iter()
        .copied()
        .filter(|card| card.supertypes.iter().any(|word| word == "legendary"))
        .collect();
    let leaders = if legends.is_empty() {
        &creatures
    } else {
        &legends
    };
    let decks: Vec<_> = (0..table.players)
        .map(|_| {
            let leader = leaders[stream.below(leaders.len() as u32) as usize];
            (Arc::clone(leader), deck(&mut stream))
        })
        .collect();
    new_commander_game(&decks, games)
}

/// Chooses at random, leaning three to one towards keeping a hand and towards playing a
/// card when it may, so that games have spells in them; and at every decision checks the
/// game.
struct Watching {
    random: Random,
    /// Who owned each card as the game was set up.
    owners: BTreeMap<u32, PlayerId>,
    stack: Vec<ObjectId>,
    deepest: usize,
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
            deepest: 0,
            trace: Vec::new(),
            hiding,
            redealt: 0,
        }
    }

    /// Every card is in exactly one zone, or has left the game with an owner who has left
    /// it, and is still its first owner's; no token or copy is a card.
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
        Ok(())
    }

    /// The seat sees the same game as in one that differs from it only in the cards the
    /// seat cannot see: another player's hand and the order of every library.
    fn hides(&mut self, game: &Game, seat: PlayerId) -> Result<(), String> {
        let mut stream = Stream::new(self.trace.len() as u64, Use::Replicates, 9);
        let other = game.sample(seat, &mut stream);
        other.check()?;
        if other.view(seat) != game.view(seat) {
            return Err(format!("seat {seat} sees a hidden card"));
        }
        let hidden = |game: &Game| {
            let places = game.players.iter().enumerate().flat_map(|(owner, player)| {
                let hand = player.hand.iter().filter(move |_| owner != seat);
                player.library.iter().chain(hand)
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
        let stayed = self
            .stack
            .iter()
            .copied()
            .filter(|id| game.stack.contains(id));
        let stayed: Vec<ObjectId> = stayed.collect();
        assert!(
            game.stack.starts_with(&stayed),
            "the stack was {:?} and is {:?}",
            self.stack,
            game.stack
        );
        self.stack.clone_from(&game.stack);
        self.deepest = self.deepest.max(game.stack.len());
        assert!(
            self.trace.len() < DECISIONS as usize,
            "the game took more than {DECISIONS} decisions"
        );
        let plays =
            |option: &Choice| matches!(option, Choice::PlayLand { .. } | Choice::Cast { .. });
        let cards: Vec<usize> = (0..decision.options.len())
            .filter(|at| plays(&decision.options[*at]))
            .collect();
        let leans = self.random.0.below(4) > 0;
        let chosen = match decision.asked {
            Asked::Mulligan if leans => 0,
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

/// Play a table's game: shuffle, draw opening hands, take mulligans, and take turns in
/// order until the game is over or each player has had the turns allowed.
fn played(table: Table, hiding: bool) -> Played {
    let mut game = set_up(table);
    let mut players = Watching::new(&game, table.seed, hiding);
    start(&mut game, &mut players);
    let turns = TURNS * table.players as u32;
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
    by_players: [u32; 5],
    commander: u32,
    won: u32,
    drawn: u32,
    unfinished: u32,
    redealt: u32,
}

impl Tally {
    fn add(&mut self, table: Table, played: &Played) {
        let decisions = played.players.trace.len() as u32;
        let game = &played.game;
        self.games += 1;
        self.decisions += decisions;
        self.most = self.most.max(decisions);
        self.by_players[table.players] += 1;
        self.commander += u32::from(table.commander);
        self.won += u32::from(game.winner().is_some());
        self.drawn += u32::from(game.drawn);
        self.unfinished += u32::from(!game.over());
        self.redealt += played.players.redealt;
    }

    fn tables(&self) -> String {
        let [_, _, two, three, four] = self.by_players;
        format!(
            "{} games ({two} of two players, {three} of three, {four} of four; {} of them Commander)",
            self.games, self.commander
        )
    }
}

/// Play the property's games, print what was checked, and fail with the smallest game
/// found that breaks the property.
fn holds(
    name: &str,
    property: impl Fn(Table, &mut Tally) -> Result<(), TestCaseError>,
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
    let outcome =
        TestRunner::new(config).run(&tables(), |table| property(table, &mut tally.borrow_mut()));
    match outcome {
        Ok(()) => println!("✓ {}", said(&tally.borrow())),
        Err(TestError::Fail(reason, table)) => {
            println!("✗ {name}: {reason}; the smallest game found is {table:?}");
            panic!("{name} does not hold");
        }
        Err(error) => panic!("{name}: {error}"),
    }
}

#[test]
fn zones_conserve_cards() {
    holds(
        "zones conserve cards",
        |table, tally| {
            let played = played(table, false);
            tally.add(table, &played);
            Ok(())
        },
        |tally| {
            format!(
                "At each of {} decisions in {}, every card a player started with was in exactly one \
                 zone, or out of the game with an owner who had left it, and no token or copy was \
                 a card.",
                tally.decisions,
                tally.tables()
            )
        },
    );
}

#[test]
fn a_seeded_game_replays_identically() {
    holds(
        "a seeded game replays identically",
        |table, tally| {
            let (first, second) = (played(table, false), played(table, false));
            prop_assert!(
                first.players.trace == second.players.trace,
                "the decisions differ"
            );
            prop_assert_eq!(&first.game.history, &second.game.history);
            prop_assert_eq!(format!("{:?}", first.game), format!("{:?}", second.game));
            tally.add(table, &first);
            Ok(())
        },
        |tally| {
            format!(
                "{} played twice from the same seed and decks put the same {} decisions with the \
                 same options, took the same choices, and ended in the same state.",
                tally.tables(),
                tally.decisions
            )
        },
    );
}

#[test]
fn every_game_ends_within_its_bounds() {
    holds(
        "every game ends within its bounds",
        |table, tally| {
            let played = played(table, false);
            let game = &played.game;
            // A game stops when it is over or the turns are used up; one that is over was
            // won, or drawn because it could not go on, and only a drawn game notes a draw.
            let over = game.over() || game.turn >= TURNS * table.players as u32;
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
            tally.add(table, &played);
            Ok(())
        },
        |tally| {
            format!(
                "{} each ended within {DECISIONS} decisions, the longest after {}: {} were won, {} \
                 were drawn because the engine's bounds stopped a loop, and {} reached the limit of \
                 {TURNS} turns a player.",
                tally.tables(),
                tally.most,
                tally.won,
                tally.drawn,
                tally.unfinished
            )
        },
    );
}

#[test]
fn a_seat_sees_only_what_it_may() {
    holds(
        "a seat sees only what it may",
        |table, tally| {
            let played = played(table, true);
            for seat in 0..table.players {
                let view = played.game.view(seat);
                let others = (0..table.players).filter(|other| *other != seat);
                for other in others {
                    prop_assert!(view.players[other].cards.is_none());
                }
                let own = view.players[seat].cards.as_ref().map(Vec::len);
                prop_assert_eq!(own, Some(view.players[seat].hand));
            }
            tally.add(table, &played);
            Ok(())
        },
        |tally| {
            format!(
                "At each of {} decisions in {}, the deciding seat saw the same game as in one dealt \
                 again with another player's hand and every library in another order, which put a \
                 card somewhere else at {} of them; no seat saw another's hand.",
                tally.decisions,
                tally.tables(),
                tally.redealt
            )
        },
    );
}

#[test]
fn different_seeds_give_different_games() {
    let table = |seed| Table {
        seed,
        players: 2,
        commander: false,
    };
    let (first, second) = (played(table(1), false), played(table(2), false));
    assert_ne!(first.game.history, second.game.history);
}

#[test]
fn random_games_cast_spells_and_answer_them() {
    // The properties above say little if the random players only pass.
    let table = |seed: u64| Table {
        seed,
        players: 2 + (seed % 3) as usize,
        commander: seed.is_multiple_of(2),
    };
    let games: Vec<Played> = (0..24).map(|seed| played(table(seed), false)).collect();
    let count = |wanted: fn(&What) -> bool| {
        let history = games.iter().flat_map(|played| &played.game.history);
        history.filter(|happened| wanted(&happened.what)).count()
    };
    let cast = count(|what| matches!(what, What::Cast(_)));
    let resolved = count(|what| matches!(what, What::Resolved(_)));
    let lost = count(|what| matches!(what, What::Lost));
    let deepest = games
        .iter()
        .map(|played| played.players.deepest)
        .max()
        .unwrap_or(0);
    println!(
        "✓ In 24 games {cast} spells were cast, {resolved} spells and abilities resolved, {lost} \
         players lost, and the deepest stack held {deepest}."
    );
    assert!(cast > 100, "{cast} spells were cast in 24 games");
    assert!(resolved >= cast);
    assert!(deepest >= 2, "the deepest stack held {deepest}");
}
