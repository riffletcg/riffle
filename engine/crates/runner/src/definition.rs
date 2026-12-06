//! The experiment definition: what to run, on which list, with which releases and seed.
//!
//! `engine/contracts/experiment.schema.json` states the same shape for other languages.
//! Paths in a definition are read from the folder the definition is in.

use std::collections::BTreeMap;

use riffle_core_api::Look;
use riffle_engine::Problem;
use riffle_engine::language::Status;
use riffle_engine_mtg::Outcome;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The version of the definition these types read.
pub const SCHEMA_VERSION: &str = "0.2.0";
/// A seed is written in JSON, whose numbers hold every whole number below this exactly.
pub const SEED_LIMIT: u64 = 1 << 53;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Experiment {
    pub schema_version: String,
    pub name: String,
    pub description: String,
    /// How the results may be used: a licence's URL or SPDX identifier, or a sentence.
    pub license: String,
    pub game: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// The list's text file. Its main section is the deck, or, for a draft, the cube.
    pub list: String,
    pub releases: Releases,
    #[serde(default)]
    pub coverage: Coverage,
    pub seed: u64,
    pub games: u64,
    pub run: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Releases {
    pub catalog: Catalog,
    /// The folder of the behaviours release; an experiment that plays no game needs none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behaviours: Option<String>,
}

/// The catalog release: its file, and the name and version it goes by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub path: String,
    pub dataset: String,
    pub version: String,
}

/// How far the behaviours of the list's items must be trusted for the run to go ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    #[serde(default = "tested")]
    pub required_status: Status,
    /// Run even though some items are below the status, and say so in the result.
    #[serde(default)]
    pub partial: bool,
}

fn tested() -> Status {
    Status::Tested
}

impl Default for Coverage {
    fn default() -> Self {
        Self {
            required_status: Status::Tested,
            partial: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Kind {
    Draws(Draws),
    Goldfish(Goldfish),
    Draft(Draft),
    Matchup(Matchup),
}

/// Opening hands and draws, with no game played: the deck is shuffled, a hand is drawn,
/// and a card is drawn each turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draws {
    pub hand: u32,
    pub turns: u32,
    pub on_the_play: bool,
    /// The groups of cards to count, each named and given as a search expression.
    pub groups: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mulligan: Option<Mulligan>,
}

/// A mulligan rule over one group: each look draws a fresh hand from the whole deck and
/// keeps it when the cards of the group in it are within the look's bounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mulligan {
    pub group: String,
    pub looks: Vec<Look>,
}

/// Games played out by one seat against an opponent who does nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goldfish {
    pub turns: u32,
    pub on_the_play: bool,
    pub policy: Policy,
    pub outcomes: Vec<Outcome>,
}

/// Games between two decks under the full rules: the list's deck against the opponent's,
/// each seat played by a policy. The list's deck goes first in the even-numbered games and
/// second in the others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matchup {
    /// The opponent's list's text file.
    pub opponent: String,
    /// The turns a game lasts at most, counting both players'; a game not over by then is
    /// unfinished.
    pub turns: u32,
    /// The policy of each seat: the list's deck's, then the opponent's.
    pub policies: Vec<Player>,
}

/// A seat's policy for whole games, by name and version: `random`, or `search` with the
/// playouts it spends on each decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Player {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playouts: Option<u32>,
}

/// The pilot's policy, by name and version, with the table it keeps opening hands by: for
/// each look, the fewest and the most lands a kept hand holds. A game with no mulligan has
/// no table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub keep: Vec<(u32, u32)>,
}

/// Packs opened by a cube's recipe, and the pools a pod of seats makes of them, with no
/// game played. The list is the cube: each card of its main section is one card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// The format document whose `packs` part is the recipe the packs are opened by.
    pub recipe: String,
    pub pod: Pod,
    /// The groups of cards to count, each named and given as a search expression.
    pub groups: BTreeMap<String, String>,
    /// The counts to ask of a pool: for each, whether it holds at least that many cards
    /// of each group.
    pub at_least: Vec<u32>,
}

/// How the seats of a pod come by their pools.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Pod {
    /// Each seat opens its packs and keeps every card.
    Sealed { seats: u32, packs: u32 },
    /// Each round every seat opens a pack, and the packs go round the table with each
    /// seat taking a card. There is a seat for each policy, in their order.
    Draft { rounds: u32, policies: Vec<Pick> },
}

impl Pod {
    pub fn seats(&self) -> u32 {
        match self {
            Self::Sealed { seats, .. } => *seats,
            Self::Draft { policies, .. } => u32::try_from(policies.len()).unwrap_or(u32::MAX),
        }
    }

    /// The packs each seat opens.
    pub fn packs(&self) -> u32 {
        let (Self::Sealed { packs, .. } | Self::Draft { rounds: packs, .. }) = self;
        *packs
    }
}

/// A seat's pick policy, by name and version. The policy `first-of-groups` takes the
/// names of the groups it prefers, the most wanted first; `random` takes none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
}

impl Kind {
    /// What about the run's own numbers cannot be run.
    fn problem(&self) -> Option<Problem> {
        match self {
            Self::Draws(Draws { turns, .. })
            | Self::Goldfish(Goldfish { turns, .. })
            | Self::Matchup(Matchup { turns, .. })
                if *turns == 0 || *turns > 100 =>
            {
                let params = [("turns", json!(turns)), ("most", json!(100))];
                Some(Problem::new("definition.turns_invalid", &params))
            }
            Self::Draws(_) | Self::Goldfish(_) => None,
            Self::Matchup(Matchup { policies, .. }) => (policies.len() != 2).then(|| {
                Problem::new(
                    "definition.seats_invalid",
                    &[("seats", json!(policies.len()))],
                )
            }),
            Self::Draft(Draft { pod, .. }) => (pod.seats() == 0 || pod.packs() == 0).then(|| {
                let params = [("seats", json!(pod.seats())), ("packs", json!(pod.packs()))];
                Problem::new("definition.pod_invalid", &params)
            }),
        }
    }
}

impl Experiment {
    /// Read a definition from its JSON and refuse what cannot be run.
    pub fn read(json: &str) -> Result<Self, Problem> {
        let experiment: Self = serde_json::from_str(json).map_err(|error| {
            let params = [
                ("error", json!(error.to_string())),
                ("line", json!(error.line())),
                ("column", json!(error.column())),
            ];
            Problem::new("definition.unreadable", &params)
        })?;
        let problem = if experiment.schema_version != SCHEMA_VERSION {
            let params = [
                ("version", json!(experiment.schema_version)),
                ("expected", json!(SCHEMA_VERSION)),
            ];
            Some(Problem::new("definition.version_unsupported", &params))
        } else if experiment.seed >= SEED_LIMIT {
            let params = [
                ("seed", json!(experiment.seed)),
                ("limit", json!(SEED_LIMIT)),
            ];
            Some(Problem::new("definition.seed_too_large", &params))
        } else if experiment.games == 0 || experiment.games > u64::from(u32::MAX) {
            let params = [
                ("games", json!(experiment.games)),
                ("most", json!(u32::MAX)),
            ];
            Some(Problem::new("definition.games_invalid", &params))
        } else {
            experiment.run.problem()
        };
        problem.map_or(Ok(experiment), Err)
    }
}
