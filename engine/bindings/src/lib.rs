//! The engine for every host language, as six functions over plain data.
//!
//! Every argument and every answer is JSON text, so a page passes what it fetched and reads
//! what comes back with `JSON.parse`. An answer that could not be given is an object whose
//! `problems` list holds each problem as a stable code and the values its message takes,
//! which the page words in its own language; an answer that could be given has an empty
//! `problems` list. Every code a function can answer with is listed, with its values, in
//! `engine/contracts/problems.json`. No function holds logic of its own: each reads its
//! arguments, calls the engine, and writes the answer. The `python`, `uniffi`, and `wasm`
//! features mark the same functions for PyO3, for UniFFI (Swift and Kotlin), and for
//! `wasm-bindgen`, as the core's bindings are marked; with none of them they are plain
//! Rust, which the tests call. Python alone also has the learner's environment, a game
//! kept in memory between decisions, which the `learner` module gives it.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use riffle_engine::environment::{self, State, Table};
use riffle_engine::library::Manifest;
use riffle_engine::policy::{self, Known};
use riffle_engine::{Hand, Played, Problem, Role, language};
use riffle_engine_runner::definition::{Opponents, SCHEMA_VERSION, SEED_LIMIT};
use riffle_engine_runner::game::{self, Context};
use riffle_engine_runner::{Behaviours, Catalog, Experiment, GAMES, Inputs, played};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("riffle_engine");

#[cfg(feature = "python")]
mod learner;

/// The native module of the Python package `riffle_engine`, which gives its names as its
/// own: the six functions, and the learner's environment, which only Python has.
#[cfg(feature = "python")]
#[pyo3::pymodule(name = "_native")]
mod python {
    #[pymodule_export]
    use super::learner::{Environment, Refused};
    /// A seed is a whole number below this.
    #[pymodule_export]
    const SEED_LIMIT: u64 = super::SEED_LIMIT;
    #[pymodule_export]
    use super::{coverage, record, reset, run, step, version};
}

/// An answer as JSON text: the value with an empty list of problems, or the problems alone.
fn answer<T: Serialize>(given: Result<T, Vec<Problem>>) -> String {
    let written = given.and_then(|value| {
        let mut written =
            serde_json::to_value(value).map_err(|error| invalid("engine.failed", error))?;
        if let Value::Object(fields) = &mut written {
            fields.insert("problems".to_owned(), json!([]));
        }
        Ok(written)
    });
    let written = written.unwrap_or_else(|problems| json!({ "problems": problems }));
    written.to_string()
}

/// A refusal of what was handed over, with the words of the reason it could not be read.
fn invalid(code: &'static str, reason: impl ToString) -> Vec<Problem> {
    vec![Problem::new(code, &[("reason", json!(reason.to_string()))])]
}

/// A refusal whose `reason` is the problem that refused it: a stable code and its values.
fn because(code: &'static str, reason: &Problem) -> Vec<Problem> {
    vec![Problem::new(code, &[("reason", json!(reason))])]
}

/// Read JSON text as what it should hold, or refuse it with the code given.
fn read<'a, T: Deserialize<'a>>(code: &'static str, json: &'a str) -> Result<T, Vec<Problem>> {
    serde_json::from_str(json).map_err(|error| invalid(code, error))
}

/// The game a setup or a release plays when it names none: the first the engine lists.
fn first_game() -> &'static str {
    GAMES[0].game()
}

/// The game named, or the problem given when the engine does not play it.
fn played_of(named: &str, code: &'static str) -> Result<Played, Vec<Problem>> {
    played(named).ok_or_else(|| vec![Problem::new(code, &[("game", json!(named))])])
}

/// What an experiment reads, as the page fetched it: each file's text.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Given {
    list: String,
    catalog: String,
    #[serde(default)]
    behaviours: Option<GivenBehaviours>,
    #[serde(default)]
    format: Option<String>,
    /// The opponent's list, or the opponents' in order.
    #[serde(default)]
    opponent: Option<Opponents>,
}

/// A behaviours release: the engine's manifest, as the repository keeps it, or the
/// platform's release manifest, as a published release holds it; and the documents, each
/// by its path in the release. A published release holds the behaviours of several games,
/// and `game` says whose to read: Magic's unless said.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GivenBehaviours {
    #[serde(default)]
    game: Option<String>,
    #[serde(default)]
    manifest: Option<String>,
    #[serde(default)]
    release: Option<String>,
    documents: BTreeMap<String, String>,
}

impl GivenBehaviours {
    fn read(self) -> Result<Behaviours, Vec<Problem>> {
        let (manifest, published) = match (self.manifest, self.release) {
            (Some(manifest), None) => (manifest, false),
            (None, Some(release)) => (release, true),
            _ => {
                return Err(invalid(
                    "engine.inputs_invalid",
                    "behaviours needs exactly one of manifest and release",
                ));
            }
        };
        Ok(Behaviours {
            manifest,
            documents: self.documents,
            published,
        })
    }
}

/// The manifest of a behaviours release handed to coverage: a release with its documents,
/// which has `documents`, or the engine's manifest alone, which has none.
fn manifest(behaviours: &str) -> Result<Manifest, Vec<Problem>> {
    let given: Value = read("engine.manifest_invalid", behaviours)?;
    let refused = |error: serde_json::Error| invalid("engine.manifest_invalid", error);
    if given.get("documents").is_none() {
        return serde_json::from_value(given).map_err(refused);
    }
    let given: GivenBehaviours = serde_json::from_value(given).map_err(refused)?;
    let game = given
        .game
        .clone()
        .unwrap_or_else(|| first_game().to_owned());
    let library = given.read()?.library(&game);
    let library = library.map_err(|reason| because("engine.manifest_invalid", &reason))?;
    Ok(library.manifest)
}

/// What a run gives the page: what the run was, and its estimates.
#[derive(Serialize)]
struct Ran {
    experiment: riffle_engine_runner::About,
    estimates: Vec<riffle_engine_runner::Row>,
}

/// The versions a run names: the engine's, the runner's, the language's, the generator's,
/// the environment's shapes', and the experiment definition's; every policy that can play
/// a seat, with its version and parameters: the engine's own, which play any game, then
/// each game's pilots; for each game, the policies that can play a seat of it; the games
/// the engine plays, Magic first, which a setup that names none is; and what each game
/// plays, as [`described`] gives it.
#[cfg_attr(feature = "python", pyo3::pyfunction)]
#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn version() -> String {
    let pilots: Vec<Known> = (GAMES.iter())
        .flat_map(|played| played.pilots)
        .copied()
        .collect();
    let by_game = |about: fn(&Played) -> Value| -> serde_json::Map<String, Value> {
        let each = GAMES
            .iter()
            .map(|played| (played.game().to_owned(), about(played)));
        each.collect()
    };
    answer(Ok::<_, Vec<Problem>>(json!({
        "engine": riffle_engine::VERSION,
        "runner": riffle_engine_runner::VERSION,
        "language": language::VERSION,
        "generator": riffle_engine_runner::generator(),
        "environment": environment::VERSION,
        "experiment": SCHEMA_VERSION,
        "game": first_game(),
        "games": GAMES.map(Played::game),
        "policies": policy::listed(&pilots),
        "seats": by_game(|played| policy::listed(played.pilots)),
        "played": by_game(described),
    })))
}

/// What a game plays, for a page to offer: each section of a list it reads beyond the main
/// deck, with what it does with the section's cards; the outcomes a goldfish game of it can
/// be asked about; its opening hand, a number of cards or `intellect`; whether it has a
/// mulligan; and what it calls each of its zones.
fn described(played: &Played) -> Value {
    let sections = played.sections.iter().map(|section| {
        let mut described = json!({"name": section.name, "role": section.role.name()});
        if let Role::Commander(commanders) = section.role {
            described["most"] = json!(commanders.most);
        }
        described
    });
    let hand = match played.hand {
        Hand::Dealt(cards) => json!(cards),
        Hand::Intellect => json!("intellect"),
    };
    let zones: serde_json::Map<String, Value> = (played.rules.zones.all())
        .map(|(zone, called)| (zone.name().to_owned(), json!(called)))
        .collect();
    json!({
        "sections": sections.collect::<Vec<_>>(),
        "outcomes": played.outcomes,
        "hand": hand,
        "mulligan": played.mulligan,
        "zones": zones,
    })
}

/// Each card of a list with the status of its behaviour, from a catalog release's names
/// and a behaviours release, and what a run would refuse the list for. The behaviours are
/// the engine's manifest, or a release as `run` takes one, its manifest and the documents
/// of the list's items, an item with no document having no behaviour. The list is read as
/// a list of the behaviours' game. A refusal is `engine.coverage_refused`, whose `reason`
/// is the problem that refused it: a catalog that does not name its release in full, or
/// behaviours built from another catalog release.
#[cfg_attr(feature = "python", pyo3::pyfunction)]
#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn coverage(list: &str, catalog: &str, behaviours: &str) -> String {
    answer((|| {
        let manifest = manifest(behaviours)?;
        let refused = |reason| because("engine.coverage_refused", &reason);
        let catalog = Catalog::read(catalog).map_err(refused)?;
        riffle_engine_runner::coverage(list, &catalog, &manifest).map_err(refused)
    })())
}

/// Run an experiment from its definition and the text of every file it names, and return
/// what the run was and its estimates.
///
/// The catalog names the release it was read from as coverage does, by `dataset`,
/// `version`, and `manifest_sha256`, beside its names, products, and rows; one that names
/// none is known by the digest of its text. The behaviours are a published release, its
/// release manifest as `release` and its documents by their paths, or the repository's,
/// its manifest as `manifest`. A refusal's `reason` is the problem that refused the run or
/// the definition, as a code and its values.
#[cfg_attr(feature = "python", pyo3::pyfunction)]
#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn run(definition: &str, inputs: &str) -> String {
    answer((|| {
        let experiment = Experiment::read(definition)
            .map_err(|reason| because("engine.definition_invalid", &reason))?;
        let given: Given = read("engine.inputs_invalid", inputs)?;
        let inputs = Inputs {
            list: given.list,
            catalog: given.catalog,
            behaviours: given.behaviours.map(GivenBehaviours::read).transpose()?,
            format: given.format,
            opponents: given
                .opponent
                .map_or_else(Vec::new, |given| given.lists().to_vec()),
        };
        let results = riffle_engine_runner::run(&experiment, &inputs, 1)
            .map_err(|reason| because("engine.run_refused", &reason))?;
        Ok(Ran {
            experiment: results.about,
            estimates: results.rows,
        })
    })())
}

/// Deal a game from a seed and a table, and play it until a person must decide. The
/// table's `game` names the game, Magic unless said.
#[cfg_attr(feature = "python", pyo3::pyfunction)]
#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn reset(seed: f64, setup: &str) -> String {
    answer(dealing(seed, setup).and_then(|(played, seed, table)| {
        environment::reset(played, seed, table).map_err(|problem| vec![problem])
    }))
}

/// Read what a game is dealt from: the game the table names, Magic unless it names one,
/// the seed as a whole number, and the table.
fn dealing(seed: f64, setup: &str) -> Result<(Played, u64, Table), Vec<Problem>> {
    // The limit is a power of two, which a double holds exactly.
    if !(seed.fract() == 0.0 && (0.0..SEED_LIMIT as f64).contains(&seed)) {
        return Err(vec![Problem::new(
            "engine.seed_invalid",
            &[("seed", json!(seed))],
        )]);
    }
    let table: Table = read("engine.setup_invalid", setup)?;
    let game = table.game.as_deref().unwrap_or(first_game());
    let played = played_of(game, "engine.setup_invalid")?;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the seed was checked to be a whole number from zero up to the limit"
    )]
    let seed = seed as u64;
    Ok((played, seed, table))
}

/// Give the person asked the option at `action`, and play on until a person must decide
/// again or the game ends.
#[cfg_attr(feature = "python", pyo3::pyfunction)]
#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn step(state: &str, action: u32) -> String {
    answer((|| {
        let state: State = read("engine.state_invalid", state)?;
        let played = played_of(&state.game, "engine.state_invalid")?;
        environment::step(played, state, action as usize).map_err(|problem| vec![problem])
    })())
}

/// The record of a game played one decision at a time, from its state: the files of its
/// run folder, `game.json`, `choices.json`, and the run record, each by its name, and the
/// run's id. The context names the game, names the catalog and behaviours releases it was
/// played with, each by `dataset`, `version`, and `manifest_sha256`, and says when it was
/// played, in seconds since 1970. The record's licence is the runner's own.
#[cfg_attr(feature = "python", pyo3::pyfunction)]
#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn record(state: &str, context: &str) -> String {
    answer((|| {
        let state: State = read("engine.state_invalid", state)?;
        let context: Context = read("engine.inputs_invalid", context)?;
        let played = played_of(&state.game, "engine.state_invalid")?;
        game::folder(played, state, &context).map_err(|problem| vec![problem])
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_cannot_be_written_is_refused_as_failed() {
        // JSON keys are text, so a map keyed by pairs cannot be written.
        let unwritable = BTreeMap::from([((1, 2), 3)]);
        let read: Value = serde_json::from_str(&answer(Ok(unwritable))).unwrap();
        assert_eq!(read["problems"][0]["code"], "engine.failed");
    }
}
