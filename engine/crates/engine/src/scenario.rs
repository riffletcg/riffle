//! Games played to test the rules: scenarios, and random games.
//!
//! A scenario is a game set up by hand, steps taken in it, and the state the rules say must
//! follow. It is data, so the same file tests a behaviour whoever wrote it, a person or a
//! parser, and runs wherever the engine does. This module holds what every game's scenarios
//! share: the header, reading one, the step loop, the queue of scripted answers, and the
//! sentences that say how a game differs from what was expected. A game's own module says
//! how its game is set up and what each of its steps does.
//!
//! A random game is dealt from decks and played out by players who choose at random; it
//! passes when it ends within its bounds in a state that checks.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::{Debug, Display};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::language::Behaviour;
use crate::library::Library;
use crate::policy::Uniform;
use crate::rng::Stream;
use crate::word::Word;
use crate::{Chooser, Game, ObjectId, PlayerId, Rules, Seats, Target, Zone};

/// A game's part of its scenarios: what sets a game up, what a step is, and what each does.
pub trait Script {
    /// The game as a scenario begins.
    type Setup: DeserializeOwned;
    /// One step taken in a scenario.
    type Step: DeserializeOwned;

    /// The game the setup gives, with the release's behaviours.
    fn set_up(setup: &Self::Setup, library: &Library) -> Result<Game, String>;

    /// Take one step, and say every way it went wrong.
    fn take(step: &Self::Step, game: &mut Game, library: &Library) -> Vec<String>;
}

/// A scenario of a game whose part is `G`.
#[derive(Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(deserialize = "G::Setup: Deserialize<'de>, G::Step: Deserialize<'de>")
)]
pub struct Scenario<G: Script> {
    /// The scenario's name, which is its file's.
    pub name: String,
    /// The numbers of the rules the scenario shows.
    pub rules: Vec<String>,
    /// What the scenario shows, in a sentence.
    pub about: String,
    setup: G::Setup,
    steps: Vec<G::Step>,
}

impl<G: Script> Scenario<G> {
    /// Read a scenario from its JSON.
    pub fn read(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|error| error.to_string())
    }

    /// Run the scenario with a release's behaviours. Returns every way the game differed
    /// from what the scenario expects, as sentences, each after the number of its step;
    /// none when it passes.
    pub fn run(&self, library: &Library) -> Vec<String> {
        let mut game = match G::set_up(&self.setup, library) {
            Ok(game) => game,
            Err(problem) => return vec![problem],
        };
        let mut problems = Vec::new();
        for (number, step) in self.steps.iter().enumerate() {
            let found = G::take(step, &mut game, library);
            let found = found.into_iter().chain(game.check().err());
            problems.extend(found.map(|problem| format!("step {}: {problem}", number + 1)));
        }
        problems
    }
}

/// Once: what a step that may repeat does unless it says otherwise.
pub fn once() -> u32 {
    1
}

/// A scenario's scripted answers, in the order given, and what went wrong with them.
pub struct Answers<A> {
    queue: VecDeque<A>,
    problems: Vec<String>,
}

impl<A: Clone + Debug> Answers<A> {
    /// The answers given, none used yet.
    pub fn new(answers: &[A]) -> Self {
        Self {
            queue: answers.iter().cloned().collect(),
            problems: Vec::new(),
        }
    }

    /// The next answer, if any is left.
    pub fn next(&self) -> Option<&A> {
        self.queue.front()
    }

    /// Use the next answer.
    pub fn take(&mut self) -> Option<A> {
        self.queue.pop_front()
    }

    /// Use the first answer that `about` picks out, wherever it is among those left.
    pub fn take_first(&mut self, about: impl FnMut(&A) -> bool) -> Option<A> {
        let place = self.queue.iter().position(about)?;
        self.queue.remove(place)
    }

    /// Note something that went wrong.
    pub fn note(&mut self, problem: String) {
        self.problems.push(problem);
    }

    /// What went wrong: the problems noted, and each answer that no decision asked for.
    pub fn problems(self) -> Vec<String> {
        let unused = self
            .queue
            .iter()
            .map(|answer| format!("nothing asked for {answer:?}"));
        self.problems.into_iter().chain(unused).collect()
    }
}

/// Whether a target is the one a scenario names: `player N`, or an object that `named`
/// says the text names.
pub fn is_target(target: &Target, text: &str, named: impl Fn(ObjectId, &str) -> bool) -> bool {
    match target {
        Target::Player(player) => text == format!("player {player}"),
        Target::Object(id) => named(*id, text),
    }
}

/// The kinds of counter of which there is at least one, with their counts.
pub fn counted(counters: &BTreeMap<Word, u32>) -> BTreeMap<Word, u32> {
    let some = counters.iter().filter(|(_, count)| **count > 0);
    some.map(|(kind, count)| (*kind, *count)).collect()
}

/// The ways a game differs from what a scenario expects, as sentences.
#[derive(Default)]
pub struct Expectations(Vec<String>);

impl Expectations {
    /// Note that `what` was expected to be one thing and is another, when the two differ.
    pub fn differs(&mut self, what: impl Display, expected: impl Display, got: impl Display) {
        let (expected, got) = (expected.to_string(), got.to_string());
        if expected != got {
            self.0
                .push(format!("expected {what} to be {expected}; it is {got}"));
        }
    }

    /// Compare a value the scenario gives with the game's, found only when one is given.
    pub fn compare<V: Debug + PartialEq>(
        &mut self,
        what: &str,
        expected: Option<&V>,
        got: impl FnOnce() -> V,
    ) {
        if let Some(expected) = expected {
            self.differs(what, format!("{expected:?}"), format!("{:?}", got()));
        }
    }

    /// Each player's life.
    pub fn life(&mut self, game: &Game, expected: Option<&Vec<i32>>) {
        self.compare("the life totals", expected, || {
            game.players().iter().map(|player| player.life).collect()
        });
    }

    /// The mana in each player's pool, as a count.
    pub fn pool(&mut self, game: &Game, what: &str, expected: Option<&Vec<u32>>) {
        self.compare(what, expected, || {
            game.players()
                .iter()
                .map(|player| player.mana.total())
                .collect()
        });
    }

    /// The number of cards in each player's zone of a kind, the zone named as the game
    /// names it.
    pub fn sizes(&mut self, game: &Game, zone: Zone, expected: Option<&Vec<usize>>) {
        let what = format!("the cards in each {}", game.rules.zones.called(zone));
        self.compare(&what, expected, || {
            let seats = 0..game.players().len();
            seats
                .map(|seat: PlayerId| game.zone(zone, seat).len())
                .collect()
        });
    }

    /// Whether the game is a draw.
    pub fn drawn(&mut self, game: &Game, expected: Option<bool>) {
        self.compare("whether the game is a draw", expected.as_ref(), || {
            game.drawn
        });
    }

    /// The sentences noted.
    pub fn found(self) -> Vec<String> {
        self.0
    }
}

/// Start a game that is dealt and not yet started, play it until it is over or `turns`
/// turns have begun, each choice put to `chooser`, and check the state it ends in.
pub fn play_out(game: &mut Game, chooser: &mut dyn Chooser, turns: u32) -> Result<(), String> {
    (game.rules.start)(game, chooser);
    (game.rules.play)(game, chooser, turns);
    game.check()
}

/// A run's numbered game of these decks between players who each choose uniformly at
/// random, played out as [`play_out`] plays it: dealt from the game's stream, with the
/// policies seeded from the game's seating stream. A panic is returned as a problem.
pub fn random_game(
    rules: &'static Rules,
    decks: &[Vec<Arc<Behaviour>>],
    seed: u64,
    game: u64,
    turns: u32,
) -> Result<Game, String> {
    let played = catch_unwind(AssertUnwindSafe(|| {
        let policies = Stream::seating(seed, game).word64();
        let mut players: Vec<Uniform> = (0..decks.len())
            .map(|seat| Uniform::new(policies, seat))
            .collect();
        let seats = players.iter_mut().map(|player| player as &mut dyn Chooser);
        let mut dealt = (rules.deal)(decks, Stream::game(seed, game));
        play_out(&mut dealt, &mut Seats(seats.collect()), turns).map(|()| dealt)
    }));
    played.unwrap_or_else(|panic| {
        let said = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|said| (*said).to_owned()));
        Err(format!("the game panicked: {}", said.unwrap_or_default()))
    })
}
