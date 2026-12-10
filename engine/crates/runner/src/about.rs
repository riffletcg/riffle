//! What a run was, beside its estimates: the definition, the software, the seats, the
//! releases read, the coverage, and the checks. A native run writes it as `experiment.json`
//! and names it in the run record; the browser is given it as data.

use riffle_engine::language::Status;
use riffle_engine::library::Built;
use riffle_engine::rng;
use serde::Serialize;

use crate::definition::{Experiment, Pick, Player, Policy};
use crate::exact::Checks;
use crate::forge;
use crate::recipe::ReadFormat;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct About {
    pub schema_version: &'static str,
    pub definition: Experiment,
    /// The SHA-256 of the definition in canonical JSON.
    pub definition_sha256: String,
    pub engine: Software,
    pub runner: Software,
    pub generator: Software,
    pub seats: Vec<Seat>,
    pub releases: Read,
    /// The format document a draft's packs were opened by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<ReadFormat>,
    pub coverage: Covered,
    pub statistics: Convention,
    pub exact_checks: Checks,
    /// Where the choices of each game are logged: only a game a person plays has a log,
    /// and an experiment's seats are all policies.
    pub choices_log: Option<String>,
    /// A matchup's comparison with Forge's games of the same decks, when one was made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forge: Option<forge::Compared>,
    /// The tables written beside this file, filled in when they are.
    pub results: Vec<Table>,
}

/// A program by its name and version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Software {
    pub name: &'static str,
    pub version: &'static str,
}

impl Software {
    /// The engine every run names.
    pub fn engine() -> Self {
        Self {
            name: "riffle-engine",
            version: riffle_engine::VERSION,
        }
    }

    /// The runner, which reads the definition and writes the record.
    pub fn runner() -> Self {
        Self {
            name: env!("CARGO_PKG_NAME"),
            version: crate::VERSION,
        }
    }

    /// The random generator every game's stream is drawn from.
    pub fn generator() -> Self {
        Self {
            name: rng::NAME,
            version: rng::VERSION,
        }
    }
}

/// The name the generator goes by in a run record.
pub fn generator() -> String {
    format!("{}/riffle-engine-stream/{}", rng::NAME, rng::VERSION)
}

/// One seat of a run: the list it plays, by its digest, and who plays it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Seat {
    pub seat: u32,
    pub list_sha256: String,
    pub game: String,
    pub format: Option<String>,
    /// The cards in the deck, or in the cube the seats of a pod share.
    pub cards: u32,
    /// The cards outside the game, which a game deals into the seat's sideboard; left out
    /// when there are none.
    #[serde(skip_serializing_if = "riffle_engine::is_zero")]
    pub sideboard: u32,
    pub policy: Option<Plays>,
}

/// A seat's policy, as the definition gives it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Plays {
    Pilot(Policy),
    Picks(Pick),
    Player(Player),
}

/// The releases a run read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Read {
    pub catalog: Built,
    pub behaviours: Option<ReadBehaviours>,
}

/// A behaviours release as a run read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReadBehaviours {
    pub dataset: String,
    /// The release's version, when the platform published it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The build that made the release; behaviours read from the repository have none.
    pub build_id: Option<String>,
    /// The SHA-256 of the manifest's and every document's digests, in canonical JSON.
    pub sha256: String,
    pub language_version: String,
    pub built_from: Built,
}

/// How far the behaviours a run played were trusted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Covered {
    pub required_status: Status,
    /// Whether the run went ahead with items below the status.
    pub partial: bool,
    pub items_below: Vec<Below>,
    /// The lowest status of any item the run played; a run that plays no game has none.
    pub lowest_status: Option<Status>,
}

/// An item below the status a run asked for, with the status it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Below {
    pub item_id: String,
    pub status: Option<Status>,
}

/// The statistical convention every estimate of a run is stated by.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Convention {
    pub level: f64,
    pub bootstrap_replicates: u64,
}

/// A table a run wrote, by its path inside the run's folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Table {
    pub path: String,
    pub sha256: String,
    pub rows: u64,
}
