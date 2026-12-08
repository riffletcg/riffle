//! Running an experiment: read what it names, refuse what cannot be trusted, play the
//! games, and state every estimate with its interval and its exact value.

use std::collections::BTreeMap;

use riffle_engine::Problem;
use riffle_engine::library::Library;
use serde_json::{Value, json};

use crate::about::{About, Convention, Read, Software};
use crate::catalog::Catalog;
use crate::definition::{Experiment, Kind, SCHEMA_VERSION};
use crate::exact::check;
use crate::list::List;
use crate::plan::{Reading, Staged};
use crate::record::{Input, canonical, digest, sha256};
use crate::results::Row;
use crate::statistics::{LEVEL, REPLICATES};

/// What an experiment reads, as text: the caller reads the files, so the same run works
/// where there are none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    pub list: String,
    pub catalog: String,
    pub behaviours: Option<Behaviours>,
    /// The format document a draft's recipe is read from.
    pub format: Option<String>,
    /// The opponents' lists, for a matchup, in the definition's order.
    pub opponents: Vec<String>,
}

/// A behaviours release as text: its manifest, and each document by its file's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Behaviours {
    pub manifest: String,
    pub documents: BTreeMap<String, String>,
    /// Whether the manifest is the platform's release manifest, as a published release
    /// holds it beside its documents in `behaviours/`, and not the engine's own.
    pub published: bool,
}

impl Behaviours {
    /// The release of a game's behaviours in memory, read as the platform published it or
    /// as the repository keeps it.
    pub fn library(&self, game: &str) -> Result<Library, Problem> {
        let documents = self.documents.values().map(String::as_str);
        let library = if self.published {
            Library::from_release(&self.manifest, game, documents)
        } else {
            Library::from_json(&self.manifest, documents)
        };
        // A game that is played refuses a behaviour naming a zone it does not have.
        let played = |library: Library| match played(game) {
            Some(played) => library.played_by(played.rules).map(|()| library),
            None => Ok(library),
        };
        library
            .and_then(played)
            .map_err(|error| Problem::new("run.behaviours_invalid", &[("error", json!(error))]))
    }

    /// The SHA-256 of the manifest's and every document's digests, in canonical JSON.
    pub fn sha256(&self) -> Result<String, String> {
        let documents: BTreeMap<&String, String> = (self.documents.iter())
            .map(|(name, text)| (name, sha256(text.as_bytes())))
            .collect();
        digest(&json!({"manifest": sha256(self.manifest.as_bytes()), "documents": documents}))
    }
}

/// The core's refusal of a deck or a sheet, by its codes.
pub(crate) fn core_refused(codes: &[&str]) -> Problem {
    Problem::new("run.core_refused", &[("codes", json!(codes))])
}

/// A problem the engine's own code raised, with its words, where the run cannot go on.
pub(crate) fn failed(error: impl ToString) -> Problem {
    Problem::new("run.failed", &[("error", json!(error.to_string()))])
}

/// Every game the engine plays, the first being the one a setup that names no game plays.
///
/// This is the one place the engine's games are listed: the runner, the bindings, and
/// through them the website read it. Adding a game is adding its crate's
/// [`riffle_engine::Played`] here.
pub const GAMES: [&riffle_engine::Played; 2] =
    [&riffle_engine_mtg::PLAYED, &riffle_engine_fab::PLAYED];

/// A game the engine plays, by its code.
pub fn played(game: &str) -> Option<riffle_engine::Played> {
    GAMES
        .into_iter()
        .find(|played| played.game() == game)
        .copied()
}

/// What a run made: what it was, its estimates, and what it read, for its record.
#[derive(Clone, Debug, PartialEq)]
pub struct Results {
    pub about: About,
    pub rows: Vec<Row>,
    pub inputs: Vec<Input>,
}

/// An experiment whose games have been played and counted, and not yet turned into
/// estimates.
pub struct Played<'a> {
    experiment: &'a Experiment,
    staged: Staged<'a>,
    counters: Vec<u64>,
    releases: Read,
}

/// Read an experiment's inputs, refuse what cannot be run, and play its games.
pub fn play<'a>(
    experiment: &'a Experiment,
    inputs: &Inputs,
    threads: usize,
) -> Result<Played<'a>, Problem> {
    let game = experiment.game.as_str();
    let Some(played) = played(game) else {
        let plays = GAMES.map(riffle_engine::Played::game);
        let params = [("game", json!(game)), ("plays", json!(plays))];
        return Err(Problem::new("run.game_unsupported", &params));
    };
    let catalog = Catalog::read(&inputs.catalog)?;
    let reading = Reading {
        experiment,
        inputs,
        played,
        release: catalog.read_as(&experiment.releases.catalog, &inputs.catalog)?,
        list: List::read(game, &inputs.list, &catalog)?,
        catalog,
    };
    let staged = match &experiment.run {
        Kind::Draws(draws) => reading.draws(draws)?,
        Kind::Goldfish(goldfish) => reading.goldfish(goldfish)?,
        Kind::Draft(draft) => reading.draft(draft)?,
        Kind::Matchup(matchup) => reading.matchup(matchup)?,
    };
    let counters = (staged.plan).tally(experiment.seed, experiment.games, threads);
    Ok(Played {
        experiment,
        releases: Read {
            catalog: reading.release,
            behaviours: staged.behaviours.clone(),
        },
        staged,
        counters,
    })
}

impl Played<'_> {
    /// What the run read, each by its digest, for its record.
    fn inputs(&self) -> Vec<Input> {
        let input = |kind, name: &str, version: &str, sha256: &str| Input {
            name: name.to_owned(),
            version: version.to_owned(),
            sha256: sha256.to_owned(),
            kind,
        };
        let release = |dataset, version, sha256| input("Dataset", dataset, version, sha256);
        let seats = &self.staged.seats;
        let list = &seats[0].list_sha256;
        let mut inputs = vec![input("File", "list", "", list)];
        let opponents = seats
            .iter()
            .skip(1)
            .filter(|seat| seat.list_sha256 != *list);
        inputs.extend(opponents.map(|seat| input("File", "opponent", "", &seat.list_sha256)));
        let catalog = &self.releases.catalog;
        inputs.push(release(
            &catalog.dataset,
            &catalog.version,
            &catalog.manifest_sha256,
        ));
        let format = self.staged.format.iter();
        inputs.extend(format.map(|read| input("File", "format", &read.version, &read.sha256)));
        inputs.extend(self.releases.behaviours.iter().map(|read| {
            let version = read.version.as_deref().or(read.build_id.as_deref());
            release(&read.dataset, version.unwrap_or_default(), &read.sha256)
        }));
        inputs
    }

    /// Turn the counts into estimates, each with its interval, and check them against
    /// the exact values.
    pub fn estimate(self, threads: usize) -> Result<Results, Problem> {
        let experiment = self.experiment;
        let (seed, games) = (experiment.seed, experiment.games);
        let mut rows = (self.staged.plan).rows(&self.counters, games, seed, threads)?;
        let exact_checks = check(&mut rows);
        let definition = serde_json::to_value(experiment).map_err(failed)?;
        let inputs = self.inputs();
        let about = About {
            schema_version: SCHEMA_VERSION,
            definition_sha256: digest(&definition).map_err(failed)?,
            definition: experiment.clone(),
            engine: Software::engine(),
            runner: Software::runner(),
            generator: Software::generator(),
            seats: self.staged.seats,
            releases: self.releases,
            format: self.staged.format,
            coverage: self.staged.coverage,
            statistics: Convention {
                level: LEVEL,
                bootstrap_replicates: REPLICATES,
            },
            exact_checks,
            choices_log: None,
            forge: None,
            results: Vec::new(),
        };
        Ok(Results {
            about,
            rows,
            inputs,
        })
    }
}

/// Run an experiment on its inputs: play its games and estimate from them.
pub fn run(experiment: &Experiment, inputs: &Inputs, threads: usize) -> Result<Results, Problem> {
    play(experiment, inputs, threads)?.estimate(threads)
}

/// The parameters of a run as its record holds them: text, whole numbers, and true or
/// false as they are, and anything with parts as canonical JSON text.
pub fn parameters(experiment: &Experiment) -> Result<BTreeMap<String, Value>, String> {
    let definition = serde_json::to_value(experiment).map_err(|error| error.to_string())?;
    let mut parameters = BTreeMap::new();
    let fields = definition
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| !matches!(name.as_str(), "seed" | "name" | "description" | "run"));
    let run = definition["run"].as_object().into_iter().flatten();
    for (name, value) in fields.chain(run) {
        let flat = match value {
            Value::Null => None,
            Value::Array(_) | Value::Object(_) => Some(Value::String(canonical(value)?)),
            scalar => Some(scalar.clone()),
        };
        if let Some(flat) = flat {
            parameters.insert(name.clone(), flat);
        }
    }
    Ok(parameters)
}
