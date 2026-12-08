//! The experiment definition: what to run, on which list, with which releases and seed.
//!
//! `engine/contracts/experiment.schema.json` states the same shape for other languages.
//! Paths in a definition are read from the folder the definition is in.

use std::collections::BTreeMap;

use riffle_core_api::Look;
use riffle_engine::Problem;
use riffle_engine::environment::MOST_SEATS;
use riffle_engine::goldfish::Outcome;
use riffle_engine::language::Status;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The version of the definition these types write.
pub const SCHEMA_VERSION: &str = "0.5.0";
/// The versions of the definition these types read, the last being the one they write;
/// [`Experiment::schema_version`] says how they differ.
pub const READS: [&str; 4] = ["0.2.0", "0.3.0", "0.4.0", SCHEMA_VERSION];
/// A seed is written in JSON, whose numbers hold every whole number below this exactly, and
/// a page passes it as a JavaScript number, which holds the same.
pub const SEED_LIMIT: u64 = 1 << 53;
/// The most turns a game or a run of draws may last.
pub const TURN_LIMIT: u32 = 100;

/// What the runner runs: a list, the releases to read it with, a seed, a number of games,
/// and what to estimate. Paths are read from the folder the definition is in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Experiment {
    /// The version of this shape. A reader of the last version reads the versions before
    /// it, each of which differs only in requiring what a later one may leave out or in
    /// allowing less: 0.2.0 a draws run's hand and turns, 0.2.0 and 0.3.0 a matchup's one
    /// opponent, a pod drafted only as a draft, and no ratings policy, and 0.2.0 to 0.4.0 a
    /// licence for the results.
    #[cfg_attr(feature = "schema", schemars(extend("enum" = READS)))]
    pub schema_version: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub name: String,
    pub description: String,
    /// The licence a definition before 0.5.0 had to give, read and not used: every record
    /// the runner writes carries its own, CC BY 4.0.
    #[serde(default, skip_serializing)]
    #[cfg_attr(feature = "schema", schemars(extend("deprecated" = true)))]
    pub license: Option<String>,
    /// The game: Magic, or Flesh and Blood, whose goldfish and matchup runs read the list's
    /// hero, weapons, and equipment beside its deck.
    pub game: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub format: Option<String>,
    /// The list's text file. Its main section is the deck, or, for a draft, the cube.
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub list: String,
    pub releases: Releases,
    /// How far the behaviours of the list's items must be trusted, tested unless said, and
    /// whether to run with items below that and say so.
    #[serde(default)]
    pub coverage: Coverage,
    #[cfg_attr(feature = "schema", schemars(range(max = SEED_LIMIT - 1)))]
    pub seed: u64,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = u32::MAX)))]
    pub games: u64,
    pub run: Kind,
}

/// The releases a list is read with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Releases {
    pub catalog: Catalog,
    /// The folder of the behaviours release; an experiment that plays no game needs none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub behaviours: Option<String>,
}

/// The catalog release: its file, and the name and version it goes by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub path: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub dataset: String,
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub version: String,
}

/// How far the behaviours of the list's items must be trusted for the run to go ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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

/// What to estimate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Draws {
    /// The cards of an opening hand. Left out, the game's own: seven in Magic, and in
    /// Flesh and Blood the intellect of the list's hero, read from the behaviours release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<u32>,
    /// The turns to count the cards seen by, a card drawn each turn. Left out, the opening
    /// hand alone. Flesh and Blood takes none: a player draws up to their intellect at the
    /// end of each turn, and what they draw depends on what they played.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = TURN_LIMIT)))]
    pub turns: Option<u32>,
    pub on_the_play: bool,
    /// The groups of cards to count, each named and given as a search expression.
    #[cfg_attr(feature = "schema", schemars(transform = schema::groups))]
    pub groups: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mulligan: Option<Mulligan>,
}

/// A mulligan rule over one group: each look draws a fresh hand from the whole deck and
/// keeps it when the cards of the group in it are within the look's bounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Mulligan {
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub group: String,
    pub looks: Vec<Look>,
}

/// Games played out by one seat against an opponent who does nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Goldfish {
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = TURN_LIMIT)))]
    pub turns: u32,
    pub on_the_play: bool,
    /// The pilot's policy, which is the game's.
    pub policy: Policy,
    pub outcomes: Vec<Outcome>,
}

/// Games between two to four decks under the full rules: the list's deck against one
/// opponent's or more, each played by a policy, one policy to each list. The decks take
/// turns to go first: in game `i` of `n` decks, the deck at seat `s` is deck `(s + i) mod
/// n`, the list's deck being deck 0 and the opponents' following in order. Magic lists
/// that each name one commander play a Commander game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(transform = schema::seated))]
#[serde(deny_unknown_fields)]
pub struct Matchup {
    /// The opponent's list's text file, or the opponents' in order.
    pub opponent: Opponents,
    /// The turns a game lasts at most, counting every player's; a game not over by then is
    /// unfinished.
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = TURN_LIMIT)))]
    pub turns: u32,
    /// The policy of each deck: the list's, then each opponent's.
    #[cfg_attr(feature = "schema", schemars(length(min = 2, max = MOST_SEATS)))]
    pub policies: Vec<Player>,
}

/// A matchup's opponents' lists: one, or several in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Opponents {
    One(#[cfg_attr(feature = "schema", schemars(length(min = 1)))] String),
    Several(
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MOST_SEATS - 1)))]
        #[cfg_attr(feature = "schema", schemars(inner(length(min = 1))))]
        Vec<String>,
    ),
}

impl Opponents {
    /// Each opponent's list, in order.
    pub fn lists(&self) -> &[String] {
        match self {
            Self::One(list) => std::slice::from_ref(list),
            Self::Several(lists) => lists,
        }
    }
}

/// A seat's policy for whole games, by name and version: `random`; `search` or `ismcts`
/// with the playouts it spends on each decision; or the game's pilot, `curve` for Magic with the
/// table it keeps opening hands by, as a goldfish pilot's, and `strike` for Flesh and Blood. A
/// parameter left out takes the policy's default, as the engine's `version()` lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(transform = schema::players))]
#[serde(deny_unknown_fields)]
pub struct Player {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub playouts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Vec<(u32, u32)>>,
}

/// The pilot's policy, by name and version, with the table it keeps opening hands by: for
/// each look, the fewest and the most lands a kept hand holds. Left out, the pilot keeps by
/// its default table; an empty table keeps every hand. A game with no mulligan has no table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(transform = schema::pilots))]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Vec<(u32, u32)>>,
}

/// Packs opened by a cube's recipe, and the pools a pod of seats makes of them, with no
/// game played. The list is the cube: each card of its main section is one card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// The format document whose `packs` part is the recipe the packs are opened by.
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub recipe: String,
    pub pod: Pod,
    /// The groups of cards to count, each named and given as a search expression.
    #[cfg_attr(feature = "schema", schemars(transform = schema::groups))]
    pub groups: BTreeMap<String, String>,
    /// The counts to ask of a pool: for each, whether it holds at least that many cards
    /// of each group.
    pub at_least: Vec<u32>,
}

/// How the seats of a pod come by their pools.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Pod {
    /// Each seat opens its packs and keeps every card.
    Sealed {
        #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
        seats: u32,
        #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
        packs: u32,
    },
    /// Each round every seat opens a pack, and the packs go round the table with each
    /// seat taking a card: to the next seat in the first round and every second round
    /// after it, and to the seat before in the others.
    Draft(Drafted),
    /// Each round the seats in turn open a pack face up, and the table takes from it one
    /// card at a time, round from the seat that opened it and back.
    Rochester(Drafted),
    /// Every pack makes one stack, from which three piles are dealt; in turn each seat
    /// takes a pile or leaves it, a card from the stack added, for the next.
    Winston(Drafted),
}

/// The seats of a pod that drafts, and the packs each opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Drafted {
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub rounds: u32,
    /// Each seat's pick policy: there is a seat for each, in their order.
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub policies: Vec<Pick>,
}

impl Pod {
    pub fn seats(&self) -> u32 {
        match self {
            Self::Sealed { seats, .. } => *seats,
            _ => riffle_engine::saturate(self.policies().len()),
        }
    }

    /// The packs each seat opens.
    pub fn packs(&self) -> u32 {
        match self {
            Self::Sealed { packs, .. } => *packs,
            Self::Draft(drafted) | Self::Rochester(drafted) | Self::Winston(drafted) => {
                drafted.rounds
            }
        }
    }

    /// Each seat's pick policy, in a pod that drafts; none in a sealed pod.
    pub fn policies(&self) -> &[Pick] {
        match self {
            Self::Sealed { .. } => &[],
            Self::Draft(drafted) | Self::Rochester(drafted) | Self::Winston(drafted) => {
                &drafted.policies
            }
        }
    }
}

/// A seat's pick policy, by name and version. The policy `first-of-groups` takes the
/// names of the groups it prefers, the most wanted first; `ratings` takes a rating for
/// each item it knows, by the item's id; `random` takes neither.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(transform = schema::picks))]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub name: String,
    pub version: String,
    /// The names of the groups the seat prefers, the most wanted first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(inner(length(min = 1))))]
    pub groups: Vec<String>,
    /// Each rated item's rating, by the item's id. Every item must be in the cube.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ratings: BTreeMap<String, serde_json::Number>,
}

impl Kind {
    /// What about the run's own numbers cannot be run.
    fn problem(&self) -> Option<Problem> {
        let turns = match self {
            Self::Draws(Draws { turns, .. }) => *turns,
            Self::Goldfish(Goldfish { turns, .. }) | Self::Matchup(Matchup { turns, .. }) => {
                Some(*turns)
            }
            Self::Draft(_) => None,
        };
        match self {
            _ if turns.is_some_and(|turns| turns == 0 || turns > TURN_LIMIT) => {
                let params = [("turns", json!(turns)), ("most", json!(TURN_LIMIT))];
                Some(Problem::new("definition.turns_invalid", &params))
            }
            Self::Draws(_) | Self::Goldfish(_) => None,
            Self::Matchup(Matchup {
                opponent, policies, ..
            }) => {
                let lists = 1 + opponent.lists().len();
                let seated = lists == policies.len() && (2..=MOST_SEATS).contains(&lists);
                let params = [("lists", json!(lists)), ("seats", json!(policies.len()))];
                (!seated).then(|| Problem::new("definition.seats_invalid", &params))
            }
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
        let problem = if !READS.contains(&experiment.schema_version.as_str()) {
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

/// The experiment definition's JSON Schema, as `engine/contracts/experiment.schema.json`
/// holds it: written from these types, with the policies each seat may be given and the
/// games the engine plays.
#[cfg(feature = "schema")]
pub fn schema() -> serde_json::Value {
    let id = "https://riffle.gg/contracts/engine/experiment.schema.json";
    let mut schema = riffle_engine::schema::contract::<Experiment>(id, "Experiment definition");
    let games = crate::GAMES.map(riffle_engine::Played::game);
    schema["properties"]["game"]["enum"] = json!(games);
    schema
}

/// What the types alone cannot say: the policies by name, version, and the parameters each
/// takes, the groups a run counts, and how many opponents a matchup's seats are for.
#[cfg(feature = "schema")]
mod schema {
    use riffle_engine::draft::PICKS;
    use riffle_engine::environment::MOST_SEATS;
    use riffle_engine::policy::{Known, POLICIES};
    use schemars::Schema;
    use serde_json::{Value, json};

    use crate::GAMES;

    /// A policy as an alternative of a seat's schema: its name, version, and words, and the
    /// parameters it takes, each with whether it must be given.
    struct Named {
        name: &'static str,
        version: &'static str,
        about: &'static str,
        takes: Vec<(&'static str, bool)>,
    }

    impl From<&Known> for Named {
        fn from(known: &Known) -> Self {
            let defaults = (known.defaults)();
            let takes = (known.params.iter())
                .map(|param| (*param, !defaults.contains_key(*param)))
                .collect();
            Self {
                name: known.name,
                version: known.version,
                about: known.about,
                takes,
            }
        }
    }

    /// Make a seat's schema one alternative to each policy, which takes those of the
    /// schema's parameters it names.
    fn named(schema: &mut Schema, policies: impl IntoIterator<Item = Named>) {
        let given = schema.get("properties").cloned().unwrap_or_default();
        let alternatives: Vec<Value> = (policies.into_iter())
            .map(|policy| {
                let mut properties =
                    json!({"name": {"const": policy.name}, "version": {"const": policy.version}});
                let mut required = vec!["name", "version"];
                for (param, must) in policy.takes {
                    properties[param] = given[param].clone();
                    if must {
                        required.push(param);
                    }
                }
                json!({
                    "type": "object",
                    "properties": properties,
                    "additionalProperties": false,
                    "required": required,
                    "description": policy.about,
                })
            })
            .collect();
        let description = schema.get("description").cloned();
        *schema = schemars::json_schema!({"oneOf": alternatives});
        if let Some(description) = description {
            schema.insert("description".into(), description);
        }
    }

    /// Every game's pilots, each once.
    fn every_pilot() -> Vec<&'static Known> {
        let mut pilots: Vec<&Known> = Vec::new();
        for pilot in GAMES.iter().flat_map(|played| played.pilots) {
            if !pilots.iter().any(|kept| kept.name == pilot.name) {
                pilots.push(pilot);
            }
        }
        pilots
    }

    /// A seat of a matchup: the engine's policies and every game's pilots.
    pub(super) fn players(schema: &mut Schema) {
        let known = POLICIES.iter().chain(every_pilot());
        named(schema, known.map(Named::from));
    }

    /// A goldfish game's pilot: every game's.
    pub(super) fn pilots(schema: &mut Schema) {
        named(schema, every_pilot().into_iter().map(Named::from));
    }

    /// A seat of a pod that drafts: the pick policies.
    pub(super) fn picks(schema: &mut Schema) {
        let picks = PICKS.iter().map(|pick| Named {
            name: pick.name,
            version: pick.version,
            about: pick.about,
            takes: pick.takes.into_iter().collect(),
        });
        named(schema, picks);
    }

    /// The groups a run counts: one at least, as many as a card's groups hold at most, each
    /// a search expression.
    pub(super) fn groups(schema: &mut Schema) {
        schema.insert("minProperties".into(), json!(1));
        schema.insert("maxProperties".into(), json!(crate::groups::MOST));
        let expression = json!({"type": "string", "minLength": 1});
        schema.insert("additionalProperties".into(), expression);
    }

    /// A list for each policy: one opponent's list, or the opponents' as many as the
    /// policies after the first.
    pub(super) fn seated(schema: &mut Schema) {
        let seats = |opponent: Value, seats: usize| {
            json!({"properties": {
                "opponent": opponent,
                "policies": {"minItems": seats, "maxItems": seats},
            }})
        };
        let one = seats(json!({"type": "string"}), 2);
        let several = (1..MOST_SEATS).map(|opponents| {
            let lists = json!({"type": "array", "minItems": opponents, "maxItems": opponents});
            seats(lists, opponents + 1)
        });
        let any: Vec<Value> = std::iter::once(one).chain(several).collect();
        schema.insert("anyOf".into(), json!(any));
    }
}
