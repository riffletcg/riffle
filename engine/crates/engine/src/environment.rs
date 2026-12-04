//! A game played one decision at a time, over plain data: the interface a person's
//! playtest and a learner use.
//!
//! The state of a game in progress is the seed, the table it was set up with, and the
//! place of every option chosen so far, in order: its log of choices. [`reset`] deals a
//! game and plays it until a person must decide; [`step`] gives that person's answer and
//! plays on until a person must decide again or the game ends. Each replays the log from
//! the start, which the engine's determinism makes exact, so the state is small, can be
//! saved or sent anywhere, and holds nothing a seat may not see but the seed.
//!
//! Each function is given the rules of the game it plays, and a table may name its game.
//! A seat is played by a person, who is asked, or by a policy, which answers at once.
//! Every answer, a person's or a policy's, goes in the log, so a replay asks no policy
//! again. What each step returns is the decision put to the person, with its options, and
//! the game as that person's seat sees it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::choice::{Asked, Choice, Chooser, Decision};
use crate::goldfish::Setup;
use crate::language::{self, Behaviour};
use crate::policy::{Policy, Search, Uniform};
use crate::problem::Problem;
use crate::rng::{Stream, Use};
use crate::state::{Game, PlayerId, Rules, Target};
use crate::view::View;

/// The version of the shapes below: a table, a state, and an observation.
pub const VERSION: &str = "0.1.0";

/// How a game is set up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// The game's code; a table that names none is Magic's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    pub seats: Vec<Seat>,
    /// The behaviour of every item the decks hold, as the release publishes them.
    pub behaviours: Vec<language::Document>,
    /// The turns a game lasts at most, counting every player's.
    pub turns: u32,
    /// A goldfish game: the first seat plays its deck out against an opponent who does
    /// nothing and takes no turns, and `turns` counts the first seat's turns.
    #[serde(default)]
    pub goldfish: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    /// The deck, each item with its count, the top of the library first before shuffling.
    /// In Flesh and Blood it holds the hero, weapons, and equipment too.
    pub deck: Vec<Entry>,
    pub plays: Plays,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub item_id: String,
    pub count: u32,
}

/// Who decides for a seat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "snake_case", deny_unknown_fields)]
pub enum Plays {
    Person,
    Random,
    Search { playouts: u32 },
}

/// A game in progress: replaying the log from the seed gives the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub version: String,
    pub game: String,
    pub seed: u64,
    pub table: Table,
    /// The place of the option chosen at every decision put to a seat, in order.
    pub log: Vec<usize>,
}

/// One decision in the log, as it reads.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Logged {
    pub seat: PlayerId,
    pub asked: Asked,
    pub choice: Choice,
    pub place: usize,
}

/// One option offered, with the name of the object it is about.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offered {
    pub choice: Choice,
    pub name: Option<String>,
}

/// The decision put to a person.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Asking {
    pub seat: PlayerId,
    pub asked: Asked,
    pub options: Vec<Offered>,
}

/// Where a game stands after a reset or a step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Observation {
    pub state: State,
    pub turn: u32,
    /// Whether the game has ended, or reached its last turn.
    pub over: bool,
    pub winner: Option<PlayerId>,
    /// The decision a person must make next, when the game is not over.
    pub asking: Option<Asking>,
    /// The game as the asked seat sees it; when no one is asked, as the first seat does.
    pub view: View,
    pub log: Vec<Logged>,
    /// Each seat's policy by name and version; a person is `person`.
    pub policies: Vec<(String, String)>,
}

/// Deal a game of the game whose rules are given and play it until a person must decide
/// or it ends.
pub fn reset(rules: &'static Rules, seed: u64, table: Table) -> Result<Observation, Problem> {
    if table.game.as_deref().is_some_and(|game| game != rules.game) {
        let params = [("game", json!(table.game)), ("plays", json!(rules.game))];
        return Err(Problem::new("engine.setup_invalid", &params));
    }
    let state = State {
        version: VERSION.to_owned(),
        game: rules.game.to_owned(),
        seed,
        table,
        log: Vec::new(),
    };
    replay(rules, state)
}

/// Give the person asked the option at `action`, and play on until a person must decide
/// again or the game ends.
pub fn step(
    rules: &'static Rules,
    mut state: State,
    action: usize,
) -> Result<Observation, Problem> {
    if state.version != VERSION || state.game != rules.game {
        let params = [
            ("version", json!(state.version)),
            ("game", json!(state.game)),
        ];
        return Err(Problem::new("engine.state_invalid", &params));
    }
    state.log.push(action);
    replay(rules, state)
}

/// Play a game from its seed and log.
fn replay(rules: &'static Rules, mut state: State) -> Result<Observation, Problem> {
    let table = &state.table;
    let seated = if table.goldfish { 1..=1 } else { 2..=4 };
    if !seated.contains(&table.seats.len()) {
        let params = [
            ("seats", json!(table.seats.len())),
            ("goldfish", json!(table.goldfish)),
        ];
        return Err(Problem::new("engine.setup_invalid", &params));
    }
    let decks = decks(table)?;
    let seats: Vec<Option<Box<dyn Policy>>> = (table.seats.iter().enumerate())
        .map(|(seat, setup)| policy(&setup.plays, state.seed, seat, table.turns))
        .collect();
    let policies = (table.seats.iter().zip(&seats))
        .map(|(_, policy)| match policy {
            Some(policy) => policy.named(),
            None => ("person", "1"),
        })
        .map(|(name, version)| (name.to_owned(), version.to_owned()))
        .collect();
    let mut replay = Replay {
        answers: &state.log,
        next: 0,
        seats,
        log: Vec::new(),
        asking: None,
        broken: None,
    };
    let stream = Stream::new(state.seed, Use::Games, 0);
    let game = if table.goldfish {
        let setup = Setup {
            turns: table.turns,
            on_the_play: true,
        };
        crate::goldfish::goldfish(rules, &decks[0], stream, setup, &mut replay)
    } else {
        let mut game = (rules.deal)(&decks, stream);
        (rules.start)(&mut game, &mut replay);
        (rules.play)(&mut game, &mut replay, table.turns);
        game
    };
    if let Some(problem) = replay.broken {
        return Err(problem);
    }
    if replay.next < state.log.len() {
        let params = [("decisions", json!(replay.next))];
        return Err(Problem::new("engine.game_over", &params));
    }
    let (log, asking) = (replay.log, replay.asking);
    state.log = log.iter().map(|logged| logged.place).collect();
    Ok(match asking {
        Some((asking, view, turn)) => Observation {
            state,
            turn,
            over: false,
            winner: None,
            asking: Some(asking),
            view,
            log,
            policies,
        },
        None => Observation {
            state,
            turn: game.turn,
            over: true,
            winner: game.winner(),
            asking: None,
            view: game.view(0),
            log,
            policies,
        },
    })
}

/// Each seat's deck from the behaviours the table holds.
fn decks(table: &Table) -> Result<Vec<Vec<Arc<Behaviour>>>, Problem> {
    let mut known = BTreeMap::new();
    for document in &table.behaviours {
        let written = serde_json::to_string(document).unwrap_or_default();
        let read = language::read(&written).map_err(|reason| {
            let params = [
                ("item_id", json!(document.item_id)),
                ("reason", json!(reason)),
            ];
            Problem::new("engine.behaviour_invalid", &params)
        })?;
        known.insert(read.item_id, read.behaviour);
    }
    let deck = |seat: &Seat| {
        let mut cards = Vec::new();
        for entry in &seat.deck {
            let behaviour = known.get(&entry.item_id).ok_or_else(|| {
                Problem::new("engine.no_behaviour", &[("item_id", json!(entry.item_id))])
            })?;
            cards.extend((0..entry.count).map(|_| Arc::clone(behaviour)));
        }
        Ok(cards)
    };
    table.seats.iter().map(deck).collect()
}

fn policy(plays: &Plays, seed: u64, seat: PlayerId, turns: u32) -> Option<Box<dyn Policy>> {
    match plays {
        Plays::Person => None,
        Plays::Random => Some(Box::new(Uniform::new(seed, seat))),
        Plays::Search { playouts } => Some(Box::new(Search::new(seed, seat, *playouts, turns))),
    }
}

/// Answers from the log, then from each seat's policy, and stops asking at the first
/// decision a person must make. The game a chooser cannot stop plays on to its end with
/// the first option chosen, and is not looked at again.
struct Replay<'a> {
    answers: &'a [usize],
    next: usize,
    seats: Vec<Option<Box<dyn Policy>>>,
    log: Vec<Logged>,
    asking: Option<(Asking, View, u32)>,
    broken: Option<Problem>,
}

impl Chooser for Replay<'_> {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        if self.asking.is_some() || self.broken.is_some() {
            return 0;
        }
        let seat = decision.player;
        let place = match (self.answers.get(self.next), &mut self.seats[seat]) {
            (Some(&answer), policy) => {
                self.next += 1;
                if answer >= decision.options.len() {
                    let params = [
                        ("action", json!(answer)),
                        ("options", json!(decision.options.len())),
                    ];
                    self.broken = Some(Problem::new("engine.action_invalid", &params));
                    return 0;
                }
                if let Some(policy) = policy {
                    policy.told(game, decision, answer);
                }
                answer
            }
            (None, Some(policy)) => policy.choose(game, decision),
            (None, None) => {
                let asking = Asking {
                    seat,
                    asked: decision.asked.clone(),
                    options: decision
                        .options
                        .iter()
                        .map(|choice| offered(game, choice))
                        .collect(),
                };
                self.asking = Some((asking, game.view(seat), game.turn));
                return 0;
            }
        };
        self.log.push(Logged {
            seat,
            asked: decision.asked.clone(),
            choice: decision.options[place].clone(),
            place,
        });
        place
    }
}

fn offered(game: &Game, choice: &Choice) -> Offered {
    let about = match choice {
        Choice::PlayLand { card, .. }
        | Choice::Cast { card, .. }
        | Choice::TurnFaceUp { card, .. } => Some(*card),
        Choice::Activate { source, .. } => Some(*source),
        Choice::Object(id) | Choice::Target(Target::Object(id)) => Some(*id),
        _ => None,
    };
    let name = about.and_then(|id| Some(game.look().of(id)?.name.to_string()));
    Offered {
        choice: choice.clone(),
        name,
    }
}
