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
//! Each function is given the game it plays: its rules, and the pilots its seats may be
//! played by beside the engine's own policies. A table may name its game. A seat is played
//! by a person, who is asked, or by a policy, which answers at once. Every answer, a
//! person's or a policy's, goes in the log, so a replay asks no policy again. What each
//! step returns is the decision put to the person, with its options, and the game as that
//! person's seat sees it.
//!
//! A learner, which takes many steps and keeps its games in memory, plays through
//! [`native::Environment`] instead: the same tables and games, with the game kept between
//! steps rather than replayed, and each seat's view encoded by its game's [`Encoding`].

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::choice::{Asked, Choice, Chooser, Decision};
use crate::goldfish::Setup;
use crate::language::{self, Behaviour};
use crate::played::Played;
use crate::policy::{self, Known, Params, Policy, Seated};
use crate::problem::Problem;
use crate::rng::Stream;
use crate::state::{Game, PlayerId, Rules, Target};
use crate::view::View;

pub mod encoding;
#[cfg(not(target_arch = "wasm32"))]
pub mod native;

pub use encoding::{Encoding, Observed, Places};

/// The most seats a game is played with: the rules are tested with two to four players.
pub const MOST_SEATS: usize = 4;

/// The version of the shapes below: a table, a state, and an observation.
pub const VERSION: &str = "0.1.0";

/// A seat played by a person, by name and version, as a table and an observation give it.
pub const PERSON: (&str, &str) = ("person", "1");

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
    /// The cards the seat has outside the game, dealt into its sideboard: a sideboard and a
    /// companion, which a companion's reveal, a wish, or learning may bring in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sideboard: Vec<Entry>,
    pub plays: Plays,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub item_id: String,
    pub count: u32,
}

/// Who decides for a seat: a person, or a policy by name with its parameters, such as
/// `{"policy": "search", "playouts": 8}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plays {
    /// `person`, or the policy's name.
    pub policy: String,
    /// The policy's version; with none, the one the engine has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(flatten)]
    pub params: Params,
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
    /// The game as the asked seat sees it. When the game is over, as the person who
    /// decided last sees it; failing that, the first seat a person plays; failing that,
    /// the first seat.
    pub view: View,
    pub log: Vec<Logged>,
    /// Each seat's policy by name and version; a person is `person`.
    pub policies: Vec<(String, String)>,
}

/// Deal a game of the game given and play it until a person must decide or it ends.
pub fn reset(played: impl Into<Played>, seed: u64, table: Table) -> Result<Observation, Problem> {
    let played = played.into();
    let rules = played.rules;
    plays(rules, table.game.as_deref())?;
    let state = State {
        version: VERSION.to_owned(),
        game: rules.game.to_owned(),
        seed,
        table,
        log: Vec::new(),
    };
    replay(played, state)
}

/// Give the person asked the option at `action`, and play on until a person must decide
/// again or the game ends.
pub fn step(
    played: impl Into<Played>,
    mut state: State,
    action: usize,
) -> Result<Observation, Problem> {
    let played = played.into();
    if state.version != VERSION || state.game != played.rules.game {
        let params = [
            ("version", json!(state.version)),
            ("game", json!(state.game)),
        ];
        return Err(Problem::new("engine.state_invalid", &params));
    }
    state.log.push(action);
    replay(played, state)
}

/// Refuse a game named that is not the one the rules play; a game not named is theirs.
fn plays(rules: &Rules, game: Option<&str>) -> Result<(), Problem> {
    if game.is_some_and(|game| game != rules.game) {
        let params = [("game", json!(game)), ("plays", json!(rules.game))];
        return Err(Problem::new("engine.setup_invalid", &params));
    }
    Ok(())
}

/// Play a game from its seed and log.
fn replay(played: Played, mut state: State) -> Result<Observation, Problem> {
    let table = &state.table;
    let Sitting {
        decks,
        sideboards,
        seats,
    } = sit(played, state.seed, table)?;
    let policies = seats
        .iter()
        .map(|policy| policy.as_ref().map_or(PERSON, |policy| policy.named()))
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
    let dealt = (&decks[..], &sideboards[..]);
    let game = play(played.rules, table, dealt, state.seed, &mut replay);
    if let Some(problem) = replay.broken {
        return Err(problem);
    }
    if replay.next < state.log.len() {
        let params = [("decisions", json!(replay.next))];
        return Err(Problem::new("engine.game_over", &params));
    }
    let shown = viewer(&replay.seats, &replay.log);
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
            view: game.view(shown),
            log,
            policies,
        },
    })
}

/// A table's seats, ready to play: each one's deck and sideboard, and its policy, or `None`
/// for a person.
struct Sitting {
    decks: Vec<Cards>,
    sideboards: Vec<Cards>,
    seats: Vec<Option<Box<dyn Policy>>>,
}

/// Seat a table: refuse a number of seats the game is not played with, and make each
/// seat's deck and policy.
fn sit(played: Played, seed: u64, table: &Table) -> Result<Sitting, Problem> {
    let seated = if table.goldfish {
        1..=1
    } else {
        2..=MOST_SEATS
    };
    if !seated.contains(&table.seats.len()) {
        let params = [
            ("seats", json!(table.seats.len())),
            ("goldfish", json!(table.goldfish)),
        ];
        return Err(Problem::new("engine.setup_invalid", &params));
    }
    let (decks, sideboards) = decks(table)?;
    let seats = (table.seats.iter().enumerate())
        .map(|(seat, setup)| {
            let seated = Seated {
                seed,
                seat,
                turns: table.turns,
            };
            policy(&setup.plays, seated, played.pilots)
        })
        .collect::<Result<Vec<_>, Problem>>()?;
    Ok(Sitting {
        decks,
        sideboards,
        seats,
    })
}

/// Deal a table's game from the seed, each seat's deck and then its sideboard, and play it
/// through, every decision put to `chooser`.
fn play(
    rules: &Rules,
    table: &Table,
    (decks, sideboards): (&[Cards], &[Cards]),
    seed: u64,
    chooser: &mut dyn Chooser,
) -> Game {
    let stream = Stream::game(seed, 0);
    if table.goldfish {
        let setup = Setup {
            turns: table.turns,
            on_the_play: true,
        };
        let (deck, sideboard) = (&decks[0], &sideboards[0]);
        return crate::goldfish::goldfish(rules, deck, sideboard, stream, setup, chooser);
    }
    let mut game = (rules.deal)(decks, stream);
    for (seat, sideboard) in sideboards.iter().enumerate() {
        game.deal_sideboard(seat, sideboard);
    }
    (rules.start)(&mut game, chooser);
    (rules.play)(&mut game, chooser, table.turns);
    game
}

/// The most cards a seat may hold, deck and sideboard, hero and equipment included: more
/// than any format plays (a Commander deck is 100 cards, and a Flesh and Blood inventory
/// can run to a few hundred), and few enough that no table can make the engine run out of
/// memory. A single entry is held to it too, since it is part of a seat's cards.
pub const DECK_LIMIT: u64 = 500;

/// One seat's deck, or its sideboard.
type Cards = Vec<Arc<Behaviour>>;

/// Each seat's cards, by seat: the decks, then the sideboards.
type Dealt = (Vec<Cards>, Vec<Cards>);

/// Each seat's deck and sideboard from the behaviours the table holds. A seat with more
/// than [`DECK_LIMIT`] cards is refused before any card is made.
fn decks(table: &Table) -> Result<Dealt, Problem> {
    for (seat, setup) in table.seats.iter().enumerate() {
        let entries = setup.deck.iter().chain(&setup.sideboard);
        let cards: u64 = entries.map(|entry| u64::from(entry.count)).sum();
        if cards > DECK_LIMIT {
            let params = [
                ("seat", json!(seat)),
                ("cards", json!(cards)),
                ("most", json!(DECK_LIMIT)),
            ];
            return Err(Problem::new("engine.setup_invalid", &params));
        }
    }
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
    let cards = |entries: &[Entry]| {
        let mut cards = Vec::new();
        for entry in entries {
            let behaviour = known.get(&entry.item_id).ok_or_else(|| {
                Problem::new("engine.no_behaviour", &[("item_id", json!(entry.item_id))])
            })?;
            cards.extend((0..entry.count).map(|_| Arc::clone(behaviour)));
        }
        Ok(cards)
    };
    let seats = table.seats.iter();
    Ok((
        seats
            .clone()
            .map(|seat| cards(&seat.deck))
            .collect::<Result<_, Problem>>()?,
        seats
            .map(|seat| cards(&seat.sideboard))
            .collect::<Result<_, Problem>>()?,
    ))
}

/// The policy a seat is played by, or `None` for a person.
fn policy(
    plays: &Plays,
    seated: Seated,
    pilots: &[Known],
) -> Result<Option<Box<dyn Policy>>, Problem> {
    let (name, version) = (plays.policy.as_str(), plays.version.as_deref());
    let person = name == PERSON.0 && version.is_none_or(|version| version == PERSON.1);
    if person && plays.params.is_empty() {
        return Ok(None);
    }
    match policy::build(name, version, &plays.params, seated, pilots) {
        Some(policy) => Ok(Some(policy)),
        None => {
            let params = [
                ("policy", json!(name)),
                ("version", json!(version)),
                ("policies", policy::listed(pilots)),
            ];
            Err(Problem::new("engine.setup_invalid", &params))
        }
    }
}

/// The seat a finished game is shown to: the person who decided last; failing that, the
/// first seat a person plays; failing that, the first seat. No other seat's hidden cards
/// are shown to a person.
fn viewer(seats: &[Option<Box<dyn Policy>>], log: &[Logged]) -> PlayerId {
    let person = |seat: &PlayerId| seats[*seat].is_none();
    let last = log.iter().rev().map(|logged| logged.seat).find(person);
    last.or_else(|| (0..seats.len()).find(person)).unwrap_or(0)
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
