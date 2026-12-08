//! What must hold in every game, whatever the players choose: checked over whole games
//! between two, three, and four players who choose at random among the options the engine
//! offers, with decks a game's own tests draw at random from its release.
//!
//! Each property plays many games and prints a sentence for what it checked.
//! `PROPTEST_CASES` sets how many games each plays. When a game breaks a property, proptest
//! looks for the smallest game that still does, and the test prints it.

use std::cell::RefCell;
use std::collections::BTreeMap;

use proptest::prelude::*;
use proptest::test_runner::{Config, TestError, TestRunner};
use riffle_engine::rng::Stream;
use riffle_engine::scenario::play_out;
use riffle_engine::{
    Asked, Choice, Chooser, Decision, Game, ObjectId, PlayerId, What, Zone, saturate,
};

/// The decisions a game may take before it is held to loop for ever. In 2,000 random games
/// of Magic the longest took 258. The engine lets the players act 300 times in one step,
/// each action asking a few questions, so a step may take a few thousand: this leaves room
/// for several such steps and none for a loop that asks questions without end.
pub const DECISIONS: usize = 50_000;

/// One game to play: the seed its decks, its shuffles, and its players' choices come from,
/// how many play, and whether it is a Commander game.
#[derive(Clone, Copy, Debug)]
pub struct Table {
    pub seed: u64,
    pub players: usize,
    pub commander: bool,
}

/// A game's random games.
pub struct Games {
    /// The game a table sets up, its decks dealt and nothing yet shuffled or drawn. Its
    /// decks are drawn from the table's seed's streams of picks, a seat's from its own, and
    /// its game is dealt from the stream of the seed's game 0.
    pub set_up: fn(Table) -> Game,
    /// Whether the game has Commander games.
    pub commander: bool,
    /// The options a random player leans three to one towards when it has priority, so
    /// that games have cards played in them.
    pub plays: fn(&Choice) -> bool,
    /// The games each property plays unless `PROPTEST_CASES` says otherwise.
    pub cases: u32,
    /// The turns each player takes at most. A game that is not over by then stops there.
    pub turns: u32,
    /// The least life the game's rules let a player have, when they set one.
    pub least_life: Option<i32>,
}

/// Chooses at random, leaning three to one towards keeping a hand and towards playing a
/// card when it may; and at every decision checks the game.
struct Watching {
    /// The stream of the choices, which is the one the table's game seeds its policies from.
    random: Stream,
    seed: u64,
    plays: fn(&Choice) -> bool,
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
    fn new(game: &Game, table: Table, plays: fn(&Choice) -> bool, hiding: bool) -> Self {
        let cards = game
            .objects()
            .filter_map(|object| Some((object.card?, object.owner)));
        Self {
            random: Stream::seating(table.seed, 0),
            seed: table.seed,
            plays,
            owners: cards.collect(),
            stack: Vec::new(),
            deepest: 0,
            trace: Vec::new(),
            hiding,
            redealt: 0,
        }
    }

    /// The state checks, which in a debug build include that the characteristics the game
    /// keeps are those the state gives; every card is in exactly one zone, or has left the
    /// game with an owner who has left it, and is still its first owner's; no token or copy
    /// is a card; and every card on the combat chain is on the battlefield.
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
            if owner.is_none_or(|owner| !game.player(owner).lost) {
                return Err(format!("card {card} left the game and its owner did not"));
            }
            held.insert(*card, owner.unwrap_or_default());
        }
        if held != self.owners {
            return Err("a card is missing, was made, or has changed owner".to_owned());
        }
        if let Some(id) = game
            .chain()
            .iter()
            .find(|id| !game.battlefield().contains(id))
        {
            return Err(format!(
                "{id:?} is on the combat chain and not on the battlefield"
            ));
        }
        Ok(())
    }

    /// The seat sees the same game as in one that differs from it only in the cards the
    /// seat cannot see: the other players' hands and the order of every library. The game
    /// is dealt again from the stream of the seat's decision.
    fn hides(&mut self, game: &Game, seat: PlayerId) -> Result<(), String> {
        let mut stream = Stream::decision(self.seed, seat, self.trace.len() as u64);
        let other = game.sample(seat, &mut stream);
        other.check()?;
        if other.view(seat) != game.view(seat) {
            return Err(format!("seat {seat} sees a hidden card"));
        }
        let hidden = |game: &Game| {
            let places = (0..game.players().len()).flat_map(|owner| {
                let hands = game
                    .rules
                    .zones
                    .hands()
                    .iter()
                    .filter(move |_| owner != seat);
                let zones = std::iter::once(&Zone::LIBRARY).chain(hands);
                zones.flat_map(move |zone| game.zone(*zone, owner))
            });
            let named = places.map(|id| game.object(*id).map(|object| object.printed.name.clone()));
            named.collect::<Vec<_>>()
        };
        self.redealt += u32::from(hidden(&other) != hidden(game));
        Ok(())
    }

    /// The stack keeps its order: what is still there of what was there at the last
    /// decision is at the bottom, in the same order, and whatever is new is above it.
    fn keeps_order(&mut self, game: &Game) {
        let stayed = self.stack.iter().filter(|id| game.stack().contains(id));
        let stayed: Vec<ObjectId> = stayed.copied().collect();
        assert!(
            game.stack().starts_with(&stayed),
            "the stack was {:?} and is {:?}",
            self.stack,
            game.stack()
        );
        self.stack = game.stack().to_vec();
        self.deepest = self.deepest.max(game.stack().len());
    }

    /// The option chosen at random, leaning towards keeping a hand and playing a card.
    fn lean(&mut self, decision: &Decision) -> usize {
        let options = &decision.options;
        let plays: Vec<usize> = (0..options.len())
            .filter(|at| (self.plays)(&options[*at]))
            .collect();
        let leans = self.random.below(4) > 0;
        let mut among = |count: usize| self.random.below(saturate(count)) as usize;
        match decision.asked {
            Asked::Mulligan if leans => 0,
            Asked::Priority if leans && !plays.is_empty() => plays[among(plays.len())],
            _ => among(options.len()),
        }
    }
}

impl Chooser for Watching {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let mut checked = self.conserves(game);
        if self.hiding && checked.is_ok() {
            checked = self.hides(game, decision.player);
        }
        if let Err(problem) = checked {
            panic!("at a decision about {:?}: {problem}", decision.asked);
        }
        self.keeps_order(game);
        assert!(
            self.trace.len() < DECISIONS,
            "the game took more than {DECISIONS} decisions"
        );
        let chosen = self.lean(decision);
        self.trace.push((decision.clone(), chosen));
        chosen
    }
}

/// A game played to its end, or to the turn limit.
pub struct Played {
    pub game: Game,
    /// The most objects the stack held at a decision.
    pub deepest: usize,
    watching: Watching,
}

/// Play a table's game: shuffle, draw opening hands, take mulligans, and take turns in
/// order until the game is over or each player has had the turns allowed, the game
/// checked at every decision; and, with `hiding`, that each deciding seat sees only what it
/// may.
pub fn played(games: &Games, table: Table, hiding: bool) -> Played {
    let mut game = (games.set_up)(table);
    let mut watching = Watching::new(&game, table, games.plays, hiding);
    let turns = games.turns * saturate::<_, u32>(table.players);
    let ended = play_out(&mut game, &mut watching, turns).and_then(|()| watching.conserves(&game));
    if let Err(problem) = ended {
        panic!("at the game's end: {problem}");
    }
    Played {
        game,
        deepest: watching.deepest,
        watching,
    }
}

/// Games played from the seeds below `count`, of two, three, and four players in turn,
/// every other one a Commander game where the game has them.
pub fn sample(games: &Games, count: u64) -> Vec<Played> {
    let table = |seed: u64| Table {
        seed,
        players: 2 + (seed % 3) as usize,
        commander: games.commander && seed.is_multiple_of(2),
    };
    (0..count)
        .map(|seed| played(games, table(seed), false))
        .collect()
}

/// How many times something happened in the games.
pub fn happened(games: &[Played], wanted: fn(&What) -> bool) -> usize {
    let history = games.iter().flat_map(|played| &played.game.history);
    history.filter(|happened| wanted(&happened.what)).count()
}

/// What a property's games came to, for the sentence it prints.
#[derive(Default)]
struct Tally {
    games: u32,
    decisions: usize,
    most: usize,
    by_players: [u32; 5],
    commander: u32,
    won: u32,
    drawn: u32,
    unfinished: u32,
    redealt: u32,
}

impl Tally {
    fn add(&mut self, table: Table, played: &Played) {
        let decisions = played.watching.trace.len();
        let game = &played.game;
        self.games += 1;
        self.decisions += decisions;
        self.most = self.most.max(decisions);
        self.by_players[table.players] += 1;
        self.commander += u32::from(table.commander);
        self.won += u32::from(game.winner().is_some());
        self.drawn += u32::from(game.drawn);
        self.unfinished += u32::from(!game.over());
        self.redealt += played.watching.redealt;
    }

    fn tables(&self, games: &Games) -> String {
        let [_, _, two, three, four] = self.by_players;
        let commander = if games.commander {
            format!("; {} of them Commander", self.commander)
        } else {
            String::new()
        };
        format!(
            "{} games ({two} of two players, {three} of three, {four} of four{commander})",
            self.games
        )
    }
}

/// Play the property's games, print what was checked, and fail with the smallest game
/// found that breaks the property.
fn holds(
    games: &Games,
    name: &str,
    property: impl Fn(Table, &mut Tally) -> Result<(), TestCaseError>,
    said: impl Fn(&Tally) -> String,
) {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(games.cases);
    let config = Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    };
    let commander = games.commander;
    let tables =
        (any::<u64>(), 2..=4usize, any::<bool>()).prop_map(move |(seed, players, wanted)| Table {
            seed,
            players,
            commander: commander && wanted,
        });
    let tally = RefCell::new(Tally::default());
    let outcome =
        TestRunner::new(config).run(&tables, |table| property(table, &mut tally.borrow_mut()));
    match outcome {
        Ok(()) => println!("✓ {}", said(&tally.borrow())),
        Err(TestError::Fail(reason, table)) => {
            println!("✗ {name}: {reason}; the smallest game found is {table:?}");
            panic!("{name} does not hold");
        }
        Err(error) => panic!("{name}: {error}"),
    }
}

/// At every decision every card is in exactly one zone, and no token or copy is a card.
pub fn zones_conserve_cards(games: &Games) {
    holds(
        games,
        "zones conserve cards",
        |table, tally| {
            tally.add(table, &played(games, table, false));
            Ok(())
        },
        |tally| {
            format!(
                "At each of {} decisions in {}, the state checked, every card a player started \
                 with was in exactly one zone, or out of the game with an owner who had left it, \
                 no token or copy was a card, and every card on the combat chain was on the \
                 battlefield.",
                tally.decisions,
                tally.tables(games)
            )
        },
    );
}

/// A game played twice from the same seed takes the same decisions and ends the same.
pub fn a_seeded_game_replays_identically(games: &Games) {
    holds(
        games,
        "a seeded game replays identically",
        |table, tally| {
            let (first, second) = (played(games, table, false), played(games, table, false));
            prop_assert!(
                first.watching.trace == second.watching.trace,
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
                tally.tables(games),
                tally.decisions
            )
        },
    );
}

/// A game ends when it is over or its turns are used up; one that is over was won, or
/// drawn because it could not go on, and only a drawn game notes a draw.
pub fn every_game_ends_within_its_bounds(games: &Games) {
    let least = games.least_life;
    holds(
        games,
        "every game ends within its bounds",
        |table, tally| {
            let played = played(games, table, false);
            let game = &played.game;
            let over =
                game.over() || game.turns_played >= games.turns * saturate::<_, u32>(table.players);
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
            for player in game.players() {
                let life = player.life;
                prop_assert!(
                    least.is_none_or(|least| life >= least),
                    "a life total is {life}"
                );
            }
            tally.add(table, &played);
            Ok(())
        },
        |tally| {
            let life = least.map_or(String::new(), |least| {
                format!(", with no player's life below {least}")
            });
            format!(
                "{} each ended within {DECISIONS} decisions, the longest after {}{life}: {} were \
                 won, {} were drawn because the engine's bounds stopped a loop, and {} reached \
                 the limit of {} turns a player.",
                tally.tables(games),
                tally.most,
                tally.won,
                tally.drawn,
                tally.unfinished,
                games.turns
            )
        },
    );
}

/// At every decision the deciding seat sees only what it may, and at the end no seat sees
/// another's hand or arsenal but those of the player it controls (724.4).
pub fn a_seat_sees_only_what_it_may(games: &Games) {
    holds(
        games,
        "a seat sees only what it may",
        |table, tally| {
            let played = played(games, table, true);
            for seat in 0..table.players {
                let view = played.game.view(seat);
                let others = view
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| *at != seat);
                for (at, other) in others {
                    let controls = played.game.sees(seat, at);
                    prop_assert_eq!(other.cards(Zone::HAND).is_some(), controls);
                    prop_assert!(
                        controls || other.cards(riffle_engine::zone!("arsenal")).is_none()
                    );
                }
                // A seat sees into each of its own zones but its library, every card of it.
                for own in &view.players[seat].zones {
                    prop_assert_eq!(own.cards.is_some(), own.zone != Zone::LIBRARY);
                    prop_assert!(
                        own.cards
                            .as_ref()
                            .is_none_or(|cards| cards.len() == own.count)
                    );
                }
            }
            tally.add(table, &played);
            Ok(())
        },
        |tally| {
            format!(
                "At each of {} decisions in {}, the deciding seat saw the same game as in one \
                 dealt again with the other players' hidden cards and every library in another \
                 order, which put a card somewhere else at {} of them; no seat saw another's \
                 hand or arsenal but a player's it controlled.",
                tally.decisions,
                tally.tables(games),
                tally.redealt
            )
        },
    );
}

/// Two seeds give two different games.
pub fn different_seeds_give_different_games(games: &Games) {
    let table = |seed| Table {
        seed,
        players: 2,
        commander: false,
    };
    let (first, second) = (
        played(games, table(1), false),
        played(games, table(2), false),
    );
    assert_ne!(first.game.history, second.game.history);
}
