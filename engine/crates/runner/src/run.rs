//! Running an experiment: read what it names, refuse what cannot be trusted, play the
//! games, and state every estimate with its interval and its exact value.

use std::collections::BTreeMap;

use riffle_core_api::{NameRow, ProductRow, Row as CatalogRow};
use riffle_core_query::Query;
use std::sync::Arc;

use riffle_engine::language::{self, Behaviour, Status};
use riffle_engine::{Problem, Rules, rng};
use riffle_engine_mtg::{Built, Library, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::definition::{
    self, Coverage, Draft, Draws, Experiment, Kind, Mulligan, Pick, Player, Policy,
};
use crate::exact::{Checks, check};
use crate::recipe::{self, Cube, ReadFormat};
use crate::record::{Input, canonical, digest, sha256};
use crate::results::Row;
use crate::statistics::{LEVEL, REPLICATES};
use crate::{draft, draws, goldfish, matchup};

/// What an experiment reads, as text: the caller reads the files, so the same run works
/// where there are none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    pub list: String,
    pub catalog: String,
    pub behaviours: Option<Behaviours>,
    /// The format document a draft's recipe is read from.
    pub format: Option<String>,
    /// The opponent's list, for a matchup.
    pub opponent: Option<String>,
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
        library.map_err(|error| Problem::new("run.behaviours_invalid", &[("error", json!(error))]))
    }
}

/// A catalog release as the engine reads it for now: one file of names, products, and the
/// rows search expressions run over. The file may name the release it was read from as
/// coverage does, by its name, version, and manifest's digest; one that does not is named
/// by the digest of its own text.
#[derive(Deserialize)]
pub(crate) struct CatalogFile {
    #[serde(default)]
    dataset: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    manifest_sha256: Option<String>,
    names: Vec<NameRow>,
    products: Vec<ProductRow>,
    rows: Vec<CatalogRow>,
}

impl CatalogFile {
    /// The row search expressions are matched against for an item.
    pub(crate) fn row(&self, item: &str) -> Result<&CatalogRow, Problem> {
        let found = self.rows.iter().find(|row| row.id == item);
        found.ok_or_else(|| Problem::new("run.catalog_row_missing", &[("item_id", json!(item))]))
    }

    /// The release the catalog was read from: the one it names, which must be the one the
    /// definition names, or else the definition's named by the digest of `text`.
    fn release(&self, named: &definition::Catalog, text: &str) -> Result<Built, Problem> {
        let Some(manifest_sha256) = &self.manifest_sha256 else {
            return Ok(Built {
                dataset: named.dataset.clone(),
                version: named.version.clone(),
                manifest_sha256: sha256(text.as_bytes()),
            });
        };
        let release = Built {
            dataset: self.dataset.clone().unwrap_or_default(),
            version: self.version.clone().unwrap_or_default(),
            manifest_sha256: manifest_sha256.clone(),
        };
        if (release.dataset.as_str(), release.version.as_str())
            != (named.dataset.as_str(), named.version.as_str())
        {
            let params = [
                (
                    "named",
                    json!({"dataset": named.dataset, "version": named.version}),
                ),
                ("catalog", json!(release)),
            ];
            return Err(Problem::new("run.catalog_mismatch", &params));
        }
        Ok(release)
    }
}

/// Parse a search expression.
pub(crate) fn search(game: &str, expression: &str) -> Result<Query, Problem> {
    riffle_core_query::parse(game, expression).map_err(|errors| {
        let codes: Vec<&str> = errors.iter().map(|error| error.code.as_str()).collect();
        let params = [("expression", json!(expression)), ("codes", json!(codes))];
        Problem::new("run.search_invalid", &params)
    })
}

/// The core's refusal of a deck or a sheet, by its codes.
pub(crate) fn core_refused(codes: &[&str]) -> Problem {
    Problem::new("run.core_refused", &[("codes", json!(codes))])
}

/// A problem the engine's own code raised, with its words, where the run cannot go on.
pub(crate) fn failed(error: impl ToString) -> Problem {
    Problem::new("run.failed", &[("error", json!(error.to_string()))])
}

/// What a run was, beside its estimates: written as `experiment.json`.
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
    /// Where the choices of each game are logged; no log is written yet.
    pub choices_log: Option<String>,
    /// The tables written beside this file, filled in when they are.
    pub results: Vec<Table>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Software {
    pub name: &'static str,
    pub version: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Seat {
    pub seat: u32,
    pub list_sha256: String,
    pub game: String,
    pub format: Option<String>,
    /// The cards in the deck, or in the cube the seats of a pod share.
    pub cards: u32,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Read {
    pub catalog: Built,
    pub behaviours: Option<ReadBehaviours>,
}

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Covered {
    pub required_status: Status,
    /// Whether the run went ahead with items below the status.
    pub partial: bool,
    pub items_below: Vec<Below>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Below {
    pub item_id: String,
    pub status: Option<Status>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Convention {
    pub level: f64,
    pub bootstrap_replicates: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Table {
    pub path: String,
    pub sha256: String,
    pub rows: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Results {
    pub about: About,
    pub rows: Vec<Row>,
    /// What the run read, for its record.
    pub inputs: Vec<Input>,
}

/// The name the generator goes by in a run record.
pub fn generator() -> String {
    format!("{}/riffle-engine-stream/{}", rng::NAME, rng::VERSION)
}

/// Whether a list's section is its main one, which is the deck, or a part of it.
pub(crate) fn main(section: &str) -> bool {
    section == "main" || section.starts_with("main/")
}

/// The rules of each game the engine plays.
pub fn rules(game: &str) -> Option<&'static Rules> {
    let games: [&'static Rules; 2] = [&riffle_engine_mtg::RULES, &riffle_engine_fab::RULES];
    games.into_iter().find(|rules| rules.game == game)
}

/// The sections of a list an experiment reads: its main section, and for a game of Flesh
/// and Blood the hero, weapons, and equipment beside it.
fn played(experiment: &Experiment, section: &str) -> bool {
    let game = matches!(experiment.run, Kind::Goldfish(_) | Kind::Matchup(_));
    let beside = experiment.game == riffle_engine_fab::GAME
        && game
        && matches!(section, "hero" | "weapons" | "equipment");
    main(section) || beside
}

/// Refuse a Flesh and Blood player's cards unless they hold exactly one hero.
fn heroes(game: &str, cards: &[Arc<Behaviour>]) -> Result<(), Problem> {
    let count = cards
        .iter()
        .filter(|card| card.types.iter().any(|kind| kind == "hero"))
        .count();
    if game == riffle_engine_fab::GAME && count != 1 {
        return Err(Problem::new(
            "run.heroes_invalid",
            &[("heroes", json!(count))],
        ));
    }
    Ok(())
}

/// The items of the sections of a list that the game plays with, with their counts, in
/// the list's order.
fn deck(
    experiment: &Experiment,
    list: &str,
    catalog: &CatalogFile,
) -> Result<Vec<(String, u32)>, Problem> {
    let read = riffle_core_lists::parse(&experiment.game, list);
    let resolved = riffle_core_lists::resolve(&read, &catalog.names, &catalog.products, None);
    if let Some(problem) = resolved.problems.first() {
        let params = [("path", json!(problem.path)), ("code", json!(problem.code))];
        return Err(Problem::new("run.list_invalid", &params));
    }
    let mut deck = Vec::new();
    for found in resolved
        .entries
        .iter()
        .filter(|found| played(experiment, &found.entry.section))
    {
        let Some(item) = &found.item_id else {
            let params = [
                ("line", json!(found.entry.line)),
                ("name", json!(found.entry.name)),
            ];
            return Err(Problem::new("run.item_unknown", &params));
        };
        deck.push((item.clone(), found.entry.count));
    }
    if deck.is_empty() {
        return Err(Problem::new("run.list_empty", &[]));
    }
    Ok(deck)
}

/// Read the behaviours release of a game and refuse it unless it was built from the
/// catalog named.
fn library(
    game: &str,
    behaviours: &Behaviours,
    catalog: &Built,
) -> Result<(Library, ReadBehaviours), Problem> {
    let library = behaviours.library(game)?;
    let manifest = &library.manifest;
    if manifest.built_from != *catalog {
        let params = [
            ("built_from", json!(manifest.built_from)),
            ("catalog", json!(catalog)),
        ];
        return Err(Problem::new("run.release_mismatch", &params));
    }
    if manifest.language_version != language::VERSION {
        let params = [
            ("language", json!(manifest.language_version)),
            ("expected", json!(language::VERSION)),
        ];
        return Err(Problem::new("run.language_unsupported", &params));
    }
    let documents: BTreeMap<&String, String> = behaviours
        .documents
        .iter()
        .map(|(name, text)| (name, sha256(text.as_bytes())))
        .collect();
    let read = ReadBehaviours {
        dataset: manifest.dataset.clone(),
        version: manifest.version.clone(),
        build_id: manifest.build_id.clone(),
        sha256: digest(
            &json!({"manifest": sha256(behaviours.manifest.as_bytes()), "documents": documents}),
        )
        .map_err(failed)?,
        language_version: manifest.language_version.clone(),
        built_from: manifest.built_from.clone(),
    };
    Ok((library, read))
}

/// Refuse a goldfish pilot the game is not played by, a mulligan table for a game with no
/// mulligan, and an outcome the game cannot have.
fn pilot(game: &str, policy: &Policy, outcomes: &[Outcome]) -> Result<(), Problem> {
    let named = (game, policy.name.as_str(), policy.version.as_str());
    if !goldfish::PILOTS.contains(&named) {
        let pilots = goldfish::PILOTS.iter().filter(|(of, _, _)| *of == game);
        let pilots = pilots.map(|(_, name, version)| json!({"name": name, "version": version}));
        let params = [
            ("name", json!(policy.name)),
            ("version", json!(policy.version)),
            ("policies", json!(pilots.collect::<Vec<_>>())),
        ];
        return Err(Problem::new("run.policy_unknown", &params));
    }
    let magic = game == riffle_engine_mtg::GAME;
    if !magic && !policy.keep.is_empty() {
        return Err(Problem::new(
            "run.mulligan_unsupported",
            &[("game", json!(game))],
        ));
    }
    let lands = outcomes
        .iter()
        .find(|outcome| matches!(outcome, Outcome::Lands(_)));
    if let Some(outcome) = lands.filter(|_| !magic) {
        let params = [
            ("outcome", json!(goldfish::label(outcome))),
            ("game", json!(game)),
        ];
        return Err(Problem::new("run.outcome_unsupported", &params));
    }
    Ok(())
}

/// Refuse a deck with an item that cannot be played, or, unless the definition allows a
/// partial run, with an item whose behaviour is below the status asked for.
fn covered(
    library: &Library,
    deck: &[(String, u32)],
    coverage: Coverage,
) -> Result<Covered, Problem> {
    let below = library.below(
        deck.iter().map(|(item, _)| item.as_str()),
        coverage.required_status,
    );
    let items = |items: Vec<&(String, Option<Status>)>| {
        let one = |(item_id, status): &(String, Option<Status>)| json!({"item_id": item_id, "status": status});
        json!(items.into_iter().map(one).collect::<Vec<_>>())
    };
    let missing: Vec<_> = below
        .iter()
        .filter(|(_, status)| status.is_none())
        .collect();
    if !missing.is_empty() {
        return Err(Problem::new(
            "run.items_without_behaviour",
            &[("items", items(missing))],
        ));
    }
    if !below.is_empty() && !coverage.partial {
        let params = [
            ("required_status", json!(coverage.required_status)),
            ("items", items(below.iter().collect())),
        ];
        return Err(Problem::new("run.coverage_below", &params));
    }
    Ok(Covered {
        required_status: coverage.required_status,
        partial: !below.is_empty(),
        items_below: below
            .into_iter()
            .map(|(item_id, status)| Below { item_id, status })
            .collect(),
    })
}

/// For each item, the named groups it is in, as one bit to a group in the order of the
/// groups' names.
fn memberships(
    experiment: &Experiment,
    groups: &BTreeMap<String, String>,
    items: &[&str],
    catalog: &CatalogFile,
) -> Result<Vec<u32>, Problem> {
    if groups.is_empty() || groups.len() > 32 {
        let params = [("groups", json!(groups.len())), ("most", json!(32))];
        return Err(Problem::new("run.groups_invalid", &params));
    }
    let mut memberships = vec![0u32; items.len()];
    for (bit, expression) in groups.values().enumerate() {
        let query = search(&experiment.game, expression)?;
        for (item, groups) in items.iter().zip(&mut memberships) {
            if query.matches(catalog.row(item)?) {
                *groups |= 1 << bit;
            }
        }
    }
    Ok(memberships)
}

/// The plan of a draws experiment: each group with its size, and each card's groups.
fn draws_plan<'a>(
    experiment: &Experiment,
    draws: &'a Draws,
    deck: &[(String, u32)],
    catalog: &CatalogFile,
) -> Result<draws::Plan<'a>, Problem> {
    let items: Vec<&str> = deck.iter().map(|(item, _)| item.as_str()).collect();
    let memberships = memberships(experiment, &draws.groups, &items, catalog)?;
    let copies = deck.iter().zip(memberships);
    let cards: Vec<u32> = copies
        .flat_map(|((_, count), groups)| std::iter::repeat_n(groups, *count as usize))
        .collect();
    let size = |bit: usize| cards.iter().filter(|card| **card >> bit & 1 == 1).count() as u32;
    let named = draws.groups.keys().enumerate();
    let groups: Vec<(String, u32)> = named.map(|(bit, name)| (name.clone(), size(bit))).collect();
    let place = |rule: &Mulligan| {
        let found = groups.iter().position(|(name, _)| *name == rule.group);
        found.ok_or_else(|| Problem::new("run.group_undefined", &[("group", json!(rule.group))]))
    };
    let mulligan = draws.mulligan.as_ref().map(place).transpose()?;
    Ok(draws::Plan {
        draws,
        groups,
        cards,
        mulligan,
    })
}

/// The plan of a draft experiment, with each item's groups read from the catalog.
fn draft_plan<'a>(
    experiment: &Experiment,
    draft: &'a Draft,
    cube: Cube,
    catalog: &CatalogFile,
) -> Result<draft::Plan<'a>, Problem> {
    let ids: Vec<&str> = cube.items.iter().map(String::as_str).collect();
    let items = memberships(experiment, &draft.groups, &ids, catalog)?;
    draft::Plan::new(draft, cube.recipe, items)
}

/// What a kind of experiment counts, with the plan it counts by.
enum Plan<'a> {
    Draws(draws::Plan<'a>),
    Goldfish(goldfish::Plan<'a>),
    Draft(draft::Plan<'a>),
    Matchup(matchup::Plan<'a>),
}

/// An experiment whose games have been played and counted, and not yet turned into
/// estimates.
pub struct Played<'a> {
    experiment: &'a Experiment,
    plan: Plan<'a>,
    counters: Vec<u64>,
    list_sha256: String,
    seats: Vec<Seat>,
    releases: Read,
    format: Option<ReadFormat>,
    coverage: Covered,
}

/// Read an experiment's inputs, refuse what cannot be run, and play its games.
pub fn play<'a>(
    experiment: &'a Experiment,
    inputs: &Inputs,
    threads: usize,
) -> Result<Played<'a>, Problem> {
    let Some(rules) = rules(&experiment.game) else {
        let plays = [riffle_engine_mtg::GAME, riffle_engine_fab::GAME];
        let params = [("game", json!(experiment.game)), ("plays", json!(plays))];
        return Err(Problem::new("run.game_unsupported", &params));
    };
    let game = experiment.game.as_str();
    let catalog: CatalogFile = serde_json::from_str(&inputs.catalog).map_err(|error| {
        Problem::new(
            "run.catalog_invalid",
            &[("error", json!(error.to_string()))],
        )
    })?;
    let catalog_read = catalog.release(&experiment.releases.catalog, &inputs.catalog)?;
    let deck = deck(experiment, &inputs.list, &catalog)?;
    let (seed, games) = (experiment.seed, experiment.games);
    let mut behaviours = None;
    let mut coverage = Covered {
        required_status: experiment.coverage.required_status,
        partial: false,
        items_below: Vec::new(),
    };
    let mut format = None;
    let mut policies = vec![None];
    // The opponent's list in a matchup, by its digest, with the cards it holds.
    let mut opponent: Option<(String, u32)> = None;
    let (plan, counters) = match &experiment.run {
        Kind::Draws(draws) => {
            let plan = draws_plan(experiment, draws, &deck, &catalog)?;
            let counters = plan.tally(seed, games, threads);
            (Plan::Draws(plan), counters)
        }
        Kind::Goldfish(goldfish) => {
            let given = inputs.behaviours.as_ref().ok_or_else(|| {
                Problem::new("run.input_missing", &[("input", json!("behaviours"))])
            })?;
            let (library, read) = library(game, given, &catalog_read)?;
            pilot(game, &goldfish.policy, &goldfish.outcomes)?;
            coverage = covered(&library, &deck, experiment.coverage)?;
            behaviours = Some(read);
            policies = vec![Some(Plays::Pilot(goldfish.policy.clone()))];
            let entries = deck.iter().map(|(item, count)| (item.as_str(), *count));
            let plan = goldfish::Plan {
                rules,
                goldfish,
                deck: library.deck(entries),
            };
            heroes(game, &plan.deck)?;
            let counters = plan.tally(seed, games, threads);
            (Plan::Goldfish(plan), counters)
        }
        Kind::Draft(draft) => {
            let document = inputs
                .format
                .as_ref()
                .ok_or_else(|| Problem::new("run.input_missing", &[("input", json!("format"))]))?;
            let cube = recipe::read(experiment, document, &deck, &catalog)?;
            format = Some(cube.format.clone());
            policies = match &draft.pod {
                definition::Pod::Sealed { seats, .. } => vec![None; *seats as usize],
                definition::Pod::Draft { policies, .. } => {
                    let picks = policies.iter().cloned();
                    picks.map(|pick| Some(Plays::Picks(pick))).collect()
                }
            };
            let plan = draft_plan(experiment, draft, cube, &catalog)?;
            let counters = plan.tally(seed, games, threads);
            (Plan::Draft(plan), counters)
        }
        Kind::Matchup(matchup) => {
            let given = inputs.behaviours.as_ref().ok_or_else(|| {
                Problem::new("run.input_missing", &[("input", json!("behaviours"))])
            })?;
            let text = inputs.opponent.as_ref().ok_or_else(|| {
                Problem::new("run.input_missing", &[("input", json!("opponent"))])
            })?;
            let theirs = self::deck(experiment, text, &catalog)?;
            let (library, read) = library(game, given, &catalog_read)?;
            let both: Vec<(String, u32)> = deck.iter().chain(&theirs).cloned().collect();
            coverage = covered(&library, &both, experiment.coverage)?;
            behaviours = Some(read);
            policies = matchup
                .policies
                .iter()
                .cloned()
                .map(Plays::Player)
                .map(Some)
                .collect();
            opponent = Some((
                sha256(text.as_bytes()),
                theirs.iter().map(|(_, count)| count).sum(),
            ));
            let cards = |deck: &[(String, u32)]| {
                library.deck(deck.iter().map(|(item, count)| (item.as_str(), *count)))
            };
            let decks = [cards(&deck), cards(&theirs)];
            for cards in &decks {
                heroes(game, cards)?;
            }
            let plan = matchup::Plan::new(rules, matchup, decks)?;
            let counters = plan.tally(seed, games, threads);
            (Plan::Matchup(plan), counters)
        }
    };
    let list_sha256 = sha256(inputs.list.as_bytes());
    let named = format.as_ref().map(|read| read.format.clone());
    let ours = (
        list_sha256.clone(),
        deck.iter().map(|(_, count)| count).sum(),
    );
    let seat = |(seat, policy): (u32, Option<Plays>)| {
        let (list_sha256, cards) = match &opponent {
            Some(theirs) if seat == 1 => theirs.clone(),
            _ => ours.clone(),
        };
        Seat {
            seat,
            list_sha256,
            game: experiment.game.clone(),
            format: named.clone().or_else(|| experiment.format.clone()),
            cards,
            policy,
        }
    };
    Ok(Played {
        experiment,
        plan,
        counters,
        seats: (0..).zip(policies).map(seat).collect(),
        list_sha256,
        releases: Read {
            catalog: catalog_read,
            behaviours,
        },
        format,
        coverage,
    })
}

impl Played<'_> {
    /// Turn the counts into estimates, each with its interval, and check them against
    /// the exact values.
    pub fn estimate(self, threads: usize) -> Result<Results, Problem> {
        let (seed, games) = (self.experiment.seed, self.experiment.games);
        let mut rows = match &self.plan {
            Plan::Draws(plan) => plan.rows(&self.counters, games)?,
            Plan::Goldfish(plan) => plan.rows(&self.counters, games, seed, threads)?,
            Plan::Draft(plan) => plan.rows(&self.counters, games)?,
            Plan::Matchup(plan) => plan.rows(&self.counters, games, seed, threads)?,
        };
        let exact_checks = check(&mut rows);
        let definition = serde_json::to_value(self.experiment).map_err(failed)?;
        let input = |kind, name: &str, version: &str, sha256: &str| Input {
            name: name.to_owned(),
            version: version.to_owned(),
            sha256: sha256.to_owned(),
            kind,
        };
        let release = |dataset, version, sha256| input("Dataset", dataset, version, sha256);
        let catalog = &self.releases.catalog;
        let mut inputs = vec![input("File", "list", "", &self.list_sha256)];
        inputs.extend(
            (self.seats.iter().skip(1))
                .filter(|seat| seat.list_sha256 != self.list_sha256)
                .map(|seat| input("File", "opponent", "", &seat.list_sha256)),
        );
        inputs.extend([release(
            &catalog.dataset,
            &catalog.version,
            &catalog.manifest_sha256,
        )]);
        inputs.extend(
            self.format
                .iter()
                .map(|read| input("File", "format", &read.version, &read.sha256)),
        );
        inputs.extend(self.releases.behaviours.iter().map(|read| {
            let version = read.version.as_deref().or(read.build_id.as_deref());
            release(&read.dataset, version.unwrap_or_default(), &read.sha256)
        }));
        let about = About {
            schema_version: crate::definition::SCHEMA_VERSION,
            definition_sha256: digest(&definition).map_err(failed)?,
            definition: self.experiment.clone(),
            engine: Software {
                name: "riffle-engine",
                version: riffle_engine::VERSION,
            },
            runner: Software {
                name: env!("CARGO_PKG_NAME"),
                version: crate::VERSION,
            },
            generator: Software {
                name: rng::NAME,
                version: rng::VERSION,
            },
            seats: self.seats,
            releases: self.releases,
            format: self.format,
            coverage: self.coverage,
            statistics: Convention {
                level: LEVEL,
                bootstrap_replicates: REPLICATES,
            },
            exact_checks,
            choices_log: None,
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
        .filter(|(name, _)| {
            !matches!(
                name.as_str(),
                "seed" | "name" | "description" | "license" | "run"
            )
        });
    let run = definition["run"].as_object().into_iter().flatten();
    for (name, value) in fields.chain(run) {
        let flat = match value {
            Value::Null => continue,
            Value::Array(_) | Value::Object(_) => Value::String(canonical(value)?),
            scalar => scalar.clone(),
        };
        parameters.insert(name.clone(), flat);
    }
    Ok(parameters)
}
