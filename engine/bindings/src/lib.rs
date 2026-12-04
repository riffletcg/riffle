//! The engine for the browser, as five functions over plain data.
//!
//! Every argument and every answer is JSON text, so a page passes what it fetched and reads
//! what comes back with `JSON.parse`. An answer that could not be given is an object whose
//! `problems` list holds each problem as a stable code and the values its message takes,
//! which the page words in its own language; an answer that could be given has an empty
//! `problems` list. No function holds logic of its own: each reads its arguments, calls the
//! engine, and writes the answer. With the `wasm` feature the same functions are exported
//! by `wasm-bindgen`; without it they are plain Rust, which the tests call.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use riffle_engine::environment::{self, State, Table};
use riffle_engine::policy::{Search, Uniform};
use riffle_engine::{Problem, Rules, language};
use riffle_engine_mtg::{GAME, Manifest};
use riffle_engine_runner::{Behaviours, Catalog, Experiment, Inputs, rules};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::wasm_bindgen;

/// A seed is a JavaScript number, which holds every whole number below this exactly.
const SEED_LIMIT: f64 = 9_007_199_254_740_992.0;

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

fn invalid(code: &'static str, reason: impl ToString) -> Vec<Problem> {
    vec![Problem::new(code, &[("reason", json!(reason.to_string()))])]
}

fn read<'a, T: Deserialize<'a>>(code: &'static str, json: &'a str) -> Result<T, Vec<Problem>> {
    serde_json::from_str(json).map_err(|error| invalid(code, error))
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
    #[serde(default)]
    opponent: Option<String>,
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

#[derive(Serialize)]
struct Ran {
    experiment: riffle_engine_runner::About,
    estimates: Vec<riffle_engine_runner::Row>,
}

/// The versions a run names: the engine's, the runner's, the language's, the generator's,
/// the environment's shapes', and each policy's.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn version() -> String {
    let policies = [
        (Uniform::NAME, Uniform::VERSION),
        (Search::NAME, Search::VERSION),
    ];
    json!({
        "engine": riffle_engine::VERSION,
        "runner": riffle_engine_runner::VERSION,
        "language": language::VERSION,
        "generator": riffle_engine_runner::generator(),
        "environment": environment::VERSION,
        "game": GAME,
        "games": [riffle_engine_mtg::GAME, riffle_engine_fab::GAME],
        "policies": policies.map(|(name, version)| json!({"name": name, "version": version})),
    })
    .to_string()
}

/// Each card of a list with the status of its behaviour, from a catalog release's names and
/// a behaviours release; refused when the behaviours were not built from that catalog
/// release. The behaviours are the engine's manifest, or a release as `run` takes one, its
/// manifest and the documents of the list's items, an item with no document having no
/// behaviour. The list is read as a list of the behaviours' game.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn coverage(list: &str, catalog_release: &str, behaviours_manifest: &str) -> String {
    answer((|| {
        let catalog: Catalog = read("engine.catalog_invalid", catalog_release)?;
        let manifest = match serde_json::from_str::<GivenBehaviours>(behaviours_manifest) {
            Ok(given) => {
                let game = given.game.clone().unwrap_or_else(|| GAME.to_owned());
                let library = given.read()?.library(&game);
                library
                    .map_err(|reason| because("engine.manifest_invalid", &reason))?
                    .manifest
            }
            Err(_) => read::<Manifest>("engine.manifest_invalid", behaviours_manifest)?,
        };
        riffle_engine_runner::coverage(&manifest.game, list, &catalog, &manifest)
            .map_err(|problem| vec![problem])
    })())
}

/// A refusal whose `reason` is the problem that refused it: a stable code and its values.
fn because(code: &'static str, reason: &Problem) -> Vec<Problem> {
    vec![Problem::new(code, &[("reason", json!(reason))])]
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
            opponent: given.opponent,
        };
        let results = riffle_engine_runner::run(&experiment, &inputs, 1)
            .map_err(|reason| because("engine.run_refused", &reason))?;
        Ok(Ran {
            experiment: results.about,
            estimates: results.rows,
        })
    })())
}

/// The rules of the game named, or the problem given when there are none.
fn game(named: &str, code: &'static str) -> Result<&'static Rules, Vec<Problem>> {
    rules(named).ok_or_else(|| vec![Problem::new(code, &[("game", json!(named))])])
}

/// Deal a game from a seed and a table, and play it until a person must decide. The
/// table's `game` names the game, Magic unless said.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn reset(seed: f64, setup: &str) -> String {
    answer((|| {
        if !(seed.fract() == 0.0 && (0.0..SEED_LIMIT).contains(&seed)) {
            return Err(vec![Problem::new(
                "engine.seed_invalid",
                &[("seed", json!(seed))],
            )]);
        }
        let table: Table = read("engine.setup_invalid", setup)?;
        let rules = game(
            table.game.as_deref().unwrap_or(GAME),
            "engine.setup_invalid",
        )?;
        environment::reset(rules, seed as u64, table).map_err(|problem| vec![problem])
    })())
}

/// Give the person asked the option at `action`, and play on until a person must decide
/// again or the game ends.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn step(state: &str, action: u32) -> String {
    answer((|| {
        let state: State = read("engine.state_invalid", state)?;
        let rules = game(&state.game, "engine.state_invalid")?;
        environment::step(rules, state, action as usize).map_err(|problem| vec![problem])
    })())
}
