//! A game played one decision at a time, recorded as a run.
//!
//! A person's playtest is a run on their device: its record says what the game was played
//! with and by whom, and every choice made in it, and stays where it was made unless the
//! person exports it. The record is a folder of three files: `game.json`, what the game
//! was; `choices.json`, the log of every decision put to a seat; and the run record, which
//! names the other two by their SHA-256. Both are made by replaying the game from its
//! state, so a record holds only what the engine itself gives.

use std::collections::BTreeMap;

use riffle_engine::Played;
use riffle_engine::environment::{self, Observation, State};
use riffle_engine::language::{self, Status};
use riffle_engine::library::Built;
use riffle_engine::{PlayerId, Problem};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::about::Software;
use crate::definition::SCHEMA_VERSION;
use crate::record::{Input, Made, Named, RECORD, Run, canonical, digest, pretty, record, sha256};
use crate::run::failed;

/// The file that says what a game was.
pub const GAME: &str = "game.json";
/// The file of a game's choices.
pub const CHOICES: &str = "choices.json";

/// What a game's record takes from its caller: what the game is called, the releases its
/// behaviours were read from, and when it was played. The record's licence is the
/// runner's own, [`LICENSE`](crate::record::LICENSE).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub name: String,
    pub description: String,
    pub releases: Releases,
    /// Seconds since 1970, in UTC.
    pub started: u64,
    pub ended: u64,
}

/// The releases a game's behaviours were read from: the catalog release, and the
/// behaviours release built from it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Releases {
    pub catalog: Built,
    pub behaviours: Built,
}

/// What a game was, beside its choices: written as `game.json`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Game {
    pub schema_version: &'static str,
    pub engine: Software,
    pub runner: Software,
    pub generator: Software,
    pub environment: Software,
    pub language_version: &'static str,
    pub game: String,
    pub seed: u64,
    /// The turns the game could last.
    pub turns: u32,
    pub goldfish: bool,
    pub seats: Vec<Seat>,
    pub releases: Releases,
    /// The SHA-256 of the behaviours the table held, in canonical JSON.
    pub behaviours_sha256: String,
    /// The lowest status of any behaviour a seat's deck or sideboard held.
    pub lowest_status: Option<Status>,
    /// The turn the game reached, whether it is over, and who won.
    pub turn: u32,
    pub over: bool,
    pub winner: Option<PlayerId>,
    /// The file of the game's choices.
    pub choices_log: &'static str,
}

/// A seat of a game: its deck, by the digest of its entries, and who played it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Seat {
    pub seat: usize,
    pub deck_sha256: String,
    pub cards: u32,
    /// The cards the seat had outside the game, in its sideboard; the table's digest names
    /// them. Left out when there are none.
    #[serde(skip_serializing_if = "riffle_engine::is_zero")]
    pub sideboard: u32,
    /// The policy's name and version; a person is `person`.
    pub policy: (String, String),
}

/// The files of a game's record, each by its name, and the run's id: the SHA-256 of the
/// run record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub files: BTreeMap<String, String>,
    pub id: String,
}

/// Replay a game from its state, as each step of the environment does.
pub fn observe(played: Played, mut state: State) -> Result<Observation, Problem> {
    if state.version != environment::VERSION {
        let params = [
            ("version", json!(state.version)),
            ("game", json!(state.game)),
        ];
        return Err(Problem::new("engine.state_invalid", &params));
    }
    match state.log.pop() {
        Some(last) => environment::step(played, state, last),
        None => environment::reset(played, state.seed, state.table),
    }
}

/// The record of a game in progress or over, from its state.
pub fn folder(played: Played, state: State, context: &Context) -> Result<Folder, Problem> {
    let observed = observe(played, state)?;
    let table = &observed.state.table;
    let digested = |value: serde_json::Value| digest(&value).map_err(failed);
    let mut seats = Vec::new();
    for (seat, (setup, policy)) in table.seats.iter().zip(&observed.policies).enumerate() {
        seats.push(Seat {
            seat,
            deck_sha256: digested(json!(setup.deck))?,
            cards: setup.deck.iter().map(|entry| entry.count).sum(),
            sideboard: setup.sideboard.iter().map(|entry| entry.count).sum(),
            policy: policy.clone(),
        });
    }
    let played = |item: &str| {
        let cards = (table.seats.iter()).flat_map(|seat| seat.deck.iter().chain(&seat.sideboard));
        cards.into_iter().any(|entry| entry.item_id == item)
    };
    let statuses = table
        .behaviours
        .iter()
        .filter(|document| played(&document.item_id));
    let game = Game {
        schema_version: SCHEMA_VERSION,
        engine: Software::engine(),
        runner: Software::runner(),
        generator: Software::generator(),
        environment: Software {
            name: "riffle-engine-environment",
            version: environment::VERSION,
        },
        language_version: language::VERSION,
        game: observed.state.game.clone(),
        seed: observed.state.seed,
        turns: table.turns,
        goldfish: table.goldfish,
        seats,
        releases: context.releases.clone(),
        behaviours_sha256: digested(json!(table.behaviours))?,
        lowest_status: statuses.map(|document| document.status).min(),
        turn: observed.turn,
        over: observed.over,
        winner: observed.winner,
        choices_log: CHOICES,
    };
    let mut files = BTreeMap::from([
        (GAME.to_owned(), pretty(&game).map_err(failed)?),
        (CHOICES.to_owned(), pretty(&observed.log).map_err(failed)?),
    ]);
    let release = |name: &str, built: &Built| Input {
        name: name.to_owned(),
        version: built.version.clone(),
        sha256: built.manifest_sha256.clone(),
        kind: "Dataset",
    };
    let releases = &context.releases;
    let inputs = vec![
        release(&releases.catalog.dataset, &releases.catalog),
        release(&releases.behaviours.dataset, &releases.behaviours),
        Input {
            name: "table".to_owned(),
            version: String::new(),
            sha256: digested(json!(table))?,
            kind: "File",
        },
    ];
    let parameters = BTreeMap::from([
        ("game".to_owned(), json!(game.game)),
        ("turns".to_owned(), json!(game.turns)),
        ("goldfish".to_owned(), json!(game.goldfish)),
    ]);
    let named = Named {
        name: &context.name,
        description: &context.description,
    };
    let made = Made {
        started: context.started,
        ended: context.ended,
        threads: 1,
    };
    let run = Run::here(&named, &made, inputs, parameters, game.seed);
    let outputs = (files.iter())
        .map(|(name, text)| (name.clone(), sha256(text.as_bytes())))
        .collect();
    let written = canonical(&record(&run, &outputs)).map_err(failed)?;
    let id = sha256(written.as_bytes());
    files.insert(RECORD.to_owned(), written);
    Ok(Folder { files, id })
}
