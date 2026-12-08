//! Each kind of experiment's plan: what it reads beside the list, what it refuses before a
//! game is played, and what it counts.

use std::sync::Arc;

use riffle_engine::goldfish::Outcome;
use riffle_engine::language::{Behaviour, Status};
use riffle_engine::library::{Built, Library};
use riffle_engine::policy::Known;
use riffle_engine::{Cards, Hand, Legality, Played, Problem, Role};
use serde_json::json;

use crate::about::{Below, Covered, Plays, ReadBehaviours, Seat};
use crate::catalog::{Catalog, built_from};
use crate::definition::{
    Coverage, Draft, Draws, Experiment, Goldfish, Matchup, Mulligan, Pod, Policy,
};
use crate::list::{self, List};
use crate::recipe::{self, ReadFormat};
use crate::record::sha256;
use crate::results::Row;
use crate::run::{Behaviours, Inputs, failed};
use crate::{draft, draws, goldfish, groups, matchup};

/// What a kind of experiment counts, with the plan it counts by.
pub(crate) enum Plan<'a> {
    Draws(draws::Plan<'a>),
    Goldfish(goldfish::Plan<'a>),
    Draft(draft::Plan<'a>),
    Matchup(matchup::Plan<'a>),
}

impl Plan<'_> {
    /// Play the games and return the counters.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        match self {
            Self::Draws(plan) => plan.tally(seed, games, threads),
            Self::Goldfish(plan) => plan.tally(seed, games, threads),
            Self::Draft(plan) => plan.tally(seed, games, threads),
            Self::Matchup(plan) => plan.tally(seed, games, threads),
        }
    }

    /// The estimates the counters give.
    pub fn rows(
        &self,
        counters: &[u64],
        games: u64,
        seed: u64,
        threads: usize,
    ) -> Result<Vec<Row>, Problem> {
        match self {
            Self::Draws(plan) => plan.rows(counters, games),
            Self::Goldfish(plan) => plan.rows(counters, games, seed, threads),
            Self::Draft(plan) => plan.rows(counters, games),
            Self::Matchup(plan) => Ok(plan.rows(counters, games, seed, threads)),
        }
    }
}

/// A plan, with what the run's record says of how it was made.
pub(crate) struct Staged<'a> {
    pub plan: Plan<'a>,
    pub seats: Vec<Seat>,
    pub behaviours: Option<ReadBehaviours>,
    pub coverage: Covered,
    pub format: Option<ReadFormat>,
}

/// A deck: each item with its count, in the list's order.
type Deck = Vec<(String, u32)>;

/// What every kind of experiment reads: the definition and its inputs, its game, the
/// catalog with the release it was read as, and the list.
pub(crate) struct Reading<'a, 'b> {
    pub experiment: &'a Experiment,
    pub inputs: &'b Inputs,
    pub played: Played,
    pub catalog: Catalog,
    pub release: Built,
    pub list: List,
}

impl<'a> Reading<'a, '_> {
    fn game(&self) -> &str {
        &self.experiment.game
    }

    /// The deck of a list: its main section, and for a game played, the sections beside it.
    /// A list with no main deck is refused, and so is a list of a game with a hero that
    /// does not name one.
    fn deck(&self, list: &List, played: bool) -> Result<Deck, Problem> {
        if let Some(problem) = list::list_empty(list.sections()) {
            return Err(problem);
        }
        if let Some(problem) = list::heroes(&self.played, list.sections()).filter(|_| played) {
            return Err(problem);
        }
        list.items(|section| list::main(section) || (played && list::beside(&self.played, section)))
    }

    /// The cards of a list a game deals outside the game, into the sideboard.
    fn sideboard(&self, list: &List) -> Result<Deck, Problem> {
        list.items(|section| list::outside(&self.played, section))
    }

    /// A seat of the experiment's own list, with what of it is the deck and what the
    /// sideboard.
    fn seat(&self, list: &str, [deck, sideboard]: [&Deck; 2], policy: Option<Plays>) -> Seat {
        let count = |cards: &Deck| cards.iter().map(|(_, count)| count).sum();
        Seat {
            seat: 0,
            list_sha256: sha256(list.as_bytes()),
            game: self.experiment.game.clone(),
            format: self.experiment.format.clone(),
            cards: count(deck),
            sideboard: count(sideboard),
            policy,
        }
    }

    /// The coverage of a run that plays no game.
    fn unplayed(&self) -> Covered {
        Covered {
            required_status: self.experiment.coverage.required_status,
            partial: false,
            items_below: Vec::new(),
            lowest_status: None,
        }
    }

    /// The behaviours release, which a game needs, read and refused unless it was built from
    /// the catalog release the run reads.
    fn library(&self) -> Result<(Library, ReadBehaviours), Problem> {
        let given = (self.inputs.behaviours.as_ref())
            .ok_or_else(|| Problem::new("run.input_missing", &[("input", json!("behaviours"))]))?;
        library(self.game(), given, &self.release)
    }

    /// Opening hands and draws.
    pub fn draws(&self, draws: &'a Draws) -> Result<Staged<'a>, Problem> {
        // A hand drawn up to the hero's intellect each turn is not counted by the turn.
        if self.played.hand == Hand::Intellect && draws.turns.is_some() {
            let params = [("game", json!(self.game())), ("turns", json!(draws.turns))];
            return Err(Problem::new("run.turns_unsupported", &params));
        }
        if !self.played.mulligan && draws.mulligan.is_some() {
            return Err(mulligan_unsupported(self.game()));
        }
        let deck = self.deck(&self.list, false)?;
        let (hand, behaviours) = match (draws.hand, self.played.hand) {
            (Some(hand), _) => (hand, None),
            (None, Hand::Dealt(hand)) => (hand, None),
            (None, Hand::Intellect) => {
                let (hand, read) = self.intellect()?;
                (hand, Some(read))
            }
        };
        let items: Vec<&str> = deck.iter().map(|(item, _)| item.as_str()).collect();
        let memberships = groups::memberships(self.game(), &draws.groups, &items, &self.catalog)?;
        let copies = deck.iter().zip(memberships);
        let cards: Vec<u32> = copies
            .flat_map(|((_, count), groups)| std::iter::repeat_n(groups, *count as usize))
            .collect();
        let named = draws.groups.keys().enumerate();
        let groups: Vec<(String, u32)> = named
            .map(|(bit, name)| (name.clone(), groups::held(&cards, bit)))
            .collect();
        let place = |rule: &Mulligan| {
            let found = groups.iter().position(|(name, _)| *name == rule.group);
            found
                .ok_or_else(|| Problem::new("run.group_undefined", &[("group", json!(rule.group))]))
        };
        let mulligan = draws.mulligan.as_ref().map(place).transpose()?;
        Ok(Staged {
            seats: vec![self.seat(&self.inputs.list, [&deck, &Deck::new()], None)],
            plan: Plan::Draws(draws::Plan {
                draws,
                hand,
                groups,
                cards,
                mulligan,
            }),
            behaviours,
            coverage: self.unplayed(),
            format: None,
        })
    }

    /// A hand as large as the intellect of the list's hero, from its behaviour.
    fn intellect(&self) -> Result<(u32, ReadBehaviours), Problem> {
        if let Some(problem) = list::heroes(&self.played, self.list.sections()) {
            return Err(problem);
        }
        let heroes = self
            .list
            .items(|section| list::hero(&self.played, section))?;
        let (library, read) = self.library()?;
        let hero = &heroes[0].0;
        let document = library.get(hero).ok_or_else(|| {
            let items = json!([{"item_id": hero, "status": null}]);
            Problem::new("run.items_without_behaviour", &[("items", items)])
        })?;
        let intellect = (document.behaviour.intellect)
            .ok_or_else(|| Problem::new("run.hand_unknown", &[("item_id", json!(hero))]))?;
        Ok((intellect, read))
    }

    /// A deck played out against an opponent who does nothing.
    pub fn goldfish(&self, goldfish: &'a Goldfish) -> Result<Staged<'a>, Problem> {
        let (library, read) = self.library()?;
        pilot(&self.played, &goldfish.policy, &goldfish.outcomes)?;
        let deck = self.deck(&self.list, true)?;
        let sideboard = self.sideboard(&self.list)?;
        let every = [&deck[..], &sideboard[..]].concat();
        let coverage = covered(&library, &every, self.experiment.coverage)?;
        self.legal(&library, &self.list, "list")?;
        let policy = Plays::Pilot(goldfish.policy.clone());
        Ok(Staged {
            seats: vec![self.seat(&self.inputs.list, [&deck, &sideboard], Some(policy))],
            plan: Plan::Goldfish(goldfish::Plan {
                played: self.played,
                goldfish,
                deck: cards(&library, &deck),
                sideboard: cards(&library, &sideboard),
            }),
            behaviours: Some(read),
            coverage,
            format: None,
        })
    }

    /// A cube's packs, opened and dealt to a pod.
    pub fn draft(&self, draft: &'a Draft) -> Result<Staged<'a>, Problem> {
        let document = (self.inputs.format.as_ref())
            .ok_or_else(|| Problem::new("run.input_missing", &[("input", json!("format"))]))?;
        let deck = self.deck(&self.list, false)?;
        let cube = recipe::read(self.experiment, document, &deck, &self.catalog)?;
        let format = cube.format.clone();
        let policies = match &draft.pod {
            Pod::Sealed { seats, .. } => vec![None; *seats as usize],
            drafted => {
                let picks = drafted.policies().iter().cloned();
                picks.map(|pick| Some(Plays::Picks(pick))).collect()
            }
        };
        let ids: Vec<&str> = cube.items.iter().map(String::as_str).collect();
        let items = groups::memberships(self.game(), &draft.groups, &ids, &self.catalog)?;
        let plan = draft::Plan::new(draft, cube.recipe, &ids, items)?;
        let seats = (0..).zip(policies).map(|(seat, policy)| Seat {
            seat,
            format: Some(format.format.clone()),
            ..self.seat(&self.inputs.list, [&deck, &Deck::new()], policy)
        });
        Ok(Staged {
            seats: seats.collect(),
            plan: Plan::Draft(plan),
            behaviours: None,
            coverage: self.unplayed(),
            format: Some(format),
        })
    }

    /// Decks played against each other: the list's, and each opponent's in order.
    pub fn matchup(&self, matchup: &'a Matchup) -> Result<Staged<'a>, Problem> {
        let (library, read) = self.library()?;
        let texts = &self.inputs.opponents;
        if texts.len() != matchup.opponent.lists().len() {
            return Err(Problem::new(
                "run.input_missing",
                &[("input", json!("opponent"))],
            ));
        }
        let read_list = |text: &String| List::read(self.game(), text, &self.catalog);
        let opponents = texts.iter().map(read_list).collect::<Result<Vec<_>, _>>()?;
        let lists: Vec<&List> = std::iter::once(&self.list).chain(&opponents).collect();
        let decks = (lists.iter())
            .map(|list| self.deck(list, true))
            .collect::<Result<Vec<_>, _>>()?;
        let sideboards = (lists.iter())
            .map(|list| self.sideboard(list))
            .collect::<Result<Vec<_>, _>>()?;
        let commanders = self.commanders(&library, &lists)?;
        let every: Deck = (decks.iter().chain(&sideboards).chain(&commanders))
            .flatten()
            .cloned()
            .collect();
        let coverage = covered(&library, &every, self.experiment.coverage)?;
        for (place, list) in lists.iter().enumerate() {
            self.legal(&library, list, if place == 0 { "list" } else { "opponent" })?;
        }
        let texts = std::iter::once(&self.inputs.list).chain(texts);
        let dealt = decks.iter().zip(&sideboards);
        let seats = (0..)
            .zip(texts.zip(dealt))
            .map(|(seat, (text, (deck, sideboard)))| {
                let policy = Plays::Player(matchup.policies[seat as usize].clone());
                Seat {
                    seat,
                    ..self.seat(text, [deck, sideboard], Some(policy))
                }
            });
        let seats = seats.collect();
        let commanders = (!commanders.is_empty()).then(|| {
            (commanders.iter())
                .map(|commander| cards(&library, commander))
                .collect()
        });
        let decks = decks.iter().map(|deck| cards(&library, deck)).collect();
        let sideboards = (sideboards.iter())
            .map(|sideboard| cards(&library, sideboard))
            .collect();
        let plan = matchup::Plan::new(self.played, matchup, [decks, sideboards], commanders)?;
        Ok(Staged {
            seats,
            plan: Plan::Matchup(plan),
            behaviours: Some(read),
            coverage,
            format: None,
        })
    }

    /// Each list's commanders, when the lists are of a Commander game: lists of a game with
    /// commanders that name theirs. None when no list names one; refused unless every list
    /// names one, or as many as the game allows that may be commanders together, such as
    /// Magic's partners.
    fn commanders(&self, library: &Library, lists: &[&List]) -> Result<Vec<Deck>, Problem> {
        let Some(rules) = self.played.commander() else {
            return Ok(Vec::new());
        };
        let commander =
            |section: &str| matches!(self.played.role(section), Some(Role::Commander(_)));
        let commanders = (lists.iter())
            .map(|list| list.items(commander))
            .collect::<Result<Vec<Deck>, _>>()?;
        let named = |commander: &Deck| commander.iter().map(|(_, count)| count).sum::<u32>();
        if commanders.iter().all(|commander| named(commander) == 0) {
            return Ok(Vec::new());
        }
        let fits = |commander: &Deck| {
            let count = named(commander) as usize;
            (1..=rules.most).contains(&count) && (rules.together)(&cards(library, commander))
        };
        let wrong = commanders.iter().position(|commander| !fits(commander));
        if let Some(place) = wrong {
            let params = [
                ("list", json!(if place == 0 { "list" } else { "opponent" })),
                ("commanders", json!(named(&commanders[place]))),
            ];
            return Err(Problem::new("run.commanders_invalid", &params));
        }
        Ok(commanders)
    }

    /// Refuse a deck that breaks the deck rules of the format the definition names. A
    /// format named for a game whose deck rules the engine does not know, such as Magic, is
    /// only recorded.
    fn legal(&self, library: &Library, list: &List, whose: &str) -> Result<(), Problem> {
        let (Some(code), Some(legal)) = (self.experiment.format.as_deref(), self.played.legal)
        else {
            return Ok(());
        };
        let section = |chosen: &dyn Fn(&str) -> bool| -> Result<Vec<Arc<Behaviour>>, Problem> {
            Ok(cards(library, &list.items(chosen)?))
        };
        let role = |section: &str| self.played.role(section);
        let deck = Cards {
            main: section(&list::main)?,
            hero: section(&|named| list::hero(&self.played, named))?
                .into_iter()
                .next(),
            beside: section(&|named| matches!(role(named), Some(Role::Beside)))?,
        };
        let problems = match legal(code, &deck) {
            Legality::Legal => return Ok(()),
            Legality::Illegal(problems) => problems,
            Legality::FormatUnknown(formats) => {
                let params = [("format", json!(code)), ("formats", json!(formats))];
                return Err(Problem::new("run.format_unknown", &params));
            }
        };
        let params = [
            ("format", json!(code)),
            ("list", json!(whose)),
            ("problems", json!(problems)),
        ];
        Err(Problem::new("run.deck_illegal", &params))
    }
}

/// The cards of a deck, one behaviour to a card.
fn cards(library: &Library, deck: &[(String, u32)]) -> Vec<Arc<Behaviour>> {
    library.deck(deck.iter().map(|(item, count)| (item.as_str(), *count)))
}

/// Read the behaviours release of a game and refuse it unless it was built from the
/// catalog release named.
fn library(
    game: &str,
    behaviours: &Behaviours,
    catalog: &Built,
) -> Result<(Library, ReadBehaviours), Problem> {
    let library = behaviours.library(game)?;
    let manifest = &library.manifest;
    built_from(manifest, catalog)?;
    if !riffle_engine::language::accepts(&manifest.language_version) {
        let params = [
            ("language", json!(manifest.language_version)),
            ("expected", json!(riffle_engine::language::VERSION)),
        ];
        return Err(Problem::new("run.language_unsupported", &params));
    }
    let read = ReadBehaviours {
        dataset: manifest.dataset.clone(),
        version: manifest.version.clone(),
        build_id: manifest.build_id.clone(),
        sha256: behaviours.sha256().map_err(failed)?,
        language_version: manifest.language_version.clone(),
        built_from: manifest.built_from.clone(),
    };
    Ok((library, read))
}

fn mulligan_unsupported(game: &str) -> Problem {
    Problem::new("run.mulligan_unsupported", &[("game", json!(game))])
}

/// A pilot as a refusal lists it, as the engine lists its policies.
fn offered(pilot: &Known) -> serde_json::Value {
    json!({"name": pilot.name, "version": pilot.version, "params": pilot.params})
}

/// Refuse a goldfish pilot the game is not played by, a mulligan table for a game with no
/// mulligan, and an outcome the game cannot have.
fn pilot(played: &Played, policy: &Policy, outcomes: &[Outcome]) -> Result<(), Problem> {
    let (game, pilots) = (played.game(), played.pilots);
    let known =
        (pilots.iter()).any(|pilot| (pilot.name, pilot.version) == (&policy.name, &policy.version));
    if !known {
        let params = [
            ("name", json!(policy.name)),
            ("version", json!(policy.version)),
            (
                "policies",
                json!(pilots.iter().map(offered).collect::<Vec<_>>()),
            ),
        ];
        return Err(Problem::new("run.policy_unknown", &params));
    }
    if !played.mulligan && policy.keep.is_some() {
        return Err(mulligan_unsupported(game));
    }
    if let Some(outcome) = outcomes.iter().find(|outcome| !played.watches(outcome)) {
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
    let items = || deck.iter().map(|(item, _)| item.as_str());
    let below = library.below(items(), coverage.required_status);
    let listed = |items: Vec<&(String, Option<Status>)>| {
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
            &[("items", listed(missing))],
        ));
    }
    if !below.is_empty() && !coverage.partial {
        let params = [
            ("required_status", json!(coverage.required_status)),
            ("items", listed(below.iter().collect())),
        ];
        return Err(Problem::new("run.coverage_below", &params));
    }
    let statuses = items().map(|item| library.get(item).map(|document| document.status));
    Ok(Covered {
        required_status: coverage.required_status,
        partial: !below.is_empty(),
        items_below: below
            .into_iter()
            .map(|(item_id, status)| Below { item_id, status })
            .collect(),
        lowest_status: statuses.min().flatten(),
    })
}
