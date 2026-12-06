//! Packs and pools: a cube's packs opened by its recipe, sealed or drafted, with no game
//! played.
//!
//! Each game of the run is one pod. It opens one pack from the full sheets and counts the
//! cards of each group in it, then deals the pod, sealed or as a draft, and asks of each
//! seat's pool whether it holds at least each number of cards of each group.
//!
//! # What has an exact value
//!
//! Cards leave a sheet without being put back, so the cards of a group among those drawn
//! from one sheet follow the hypergeometric distribution, which the core gives exactly.
//! A count has a closed form in the core when it is a fixed number of cards and one such
//! draw:
//!
//! - **A pack**, when no slot chooses between sheets and at most one of the sheets it
//!   draws from holds both cards of the group and cards outside it. A sheet wholly inside
//!   the group adds a fixed number of cards, and one wholly outside adds none.
//! - **A sealed pool**, under the same condition, when no voucher can be dealt. A seat's
//!   packs together are one larger draw from each sheet.
//! - **A drafted pool**, when every seat's policy is `random`, the packs come from one
//!   sheet, and no voucher can be dealt. Seats that pick without looking deal the cards
//!   out evenly, so each pool is a draw of its size from the sheet. A seat that picks by
//!   what the cards are takes the cards it wants out of the packs the others see, and no
//!   seat's pool is such a draw any longer.
//!
//! No other count has an exact value here. A slot that chooses between sheets by weight
//! gives a mixture of draws, cards of a group drawn from two sheets give a sum of two
//! independent draws, and a voucher gives a draw whose size depends on another. The core
//! has no function for any of the three.

use riffle_core_api::Exact;
use riffle_core_math::draw;
use riffle_engine::draft::{FirstOfGroups, Pod, Recipe, Seat, random};
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Chooser, Problem, Random, Seats};
use serde_json::json;

use crate::definition::{self, Draft, Pick};
use crate::results::Row;
use crate::run::core_refused;
use crate::tally::count;

/// What is counted, worked out from the definition, the cube, and the recipe.
pub(crate) struct Plan<'a> {
    draft: &'a Draft,
    /// A pod of the definition's seats and packs, for each thread to copy.
    pod: Pod,
    /// Each seat's policy, in a draft; none in a sealed pod.
    pickers: Vec<Picker>,
    /// The groups' names, in name order.
    groups: Vec<String>,
    /// For each item of the cube, the groups it is in, as one bit to a group.
    items: Vec<u32>,
}

/// A seat's pick policy.
#[derive(Clone)]
enum Picker {
    Random,
    FirstOfGroups(FirstOfGroups),
}

impl Picker {
    /// The policy a definition names, or why there is no such policy. `items` gives the
    /// groups each item is in, one bit to a group in the order of `groups`.
    fn named(pick: &Pick, groups: &[String], items: &[u32]) -> Result<Self, Problem> {
        let (name, version) = (pick.name.as_str(), pick.version.as_str());
        let members = |group: &String| -> Result<Vec<u32>, Problem> {
            let bit = groups
                .iter()
                .position(|known| known == group)
                .ok_or_else(|| Problem::new("run.group_undefined", &[("group", json!(group))]))?;
            let numbered = (0..).zip(items);
            Ok(numbered
                .filter(|(_, groups)| **groups >> bit & 1 == 1)
                .map(|(item, _)| item)
                .collect())
        };
        match (name, version) {
            (random::NAME, random::VERSION) if pick.groups.is_empty() => Ok(Self::Random),
            (random::NAME, random::VERSION) => Err(Problem::new(
                "run.policy_takes_no_groups",
                &[("name", json!(name))],
            )),
            (FirstOfGroups::NAME, FirstOfGroups::VERSION) => {
                let preferred: Result<Vec<Vec<u32>>, Problem> =
                    pick.groups.iter().map(members).collect();
                Ok(Self::FirstOfGroups(FirstOfGroups::new(&preferred?)))
            }
            _ => {
                let params = [
                    ("name", json!(name)),
                    ("version", json!(version)),
                    (
                        "policies",
                        json!([
                            {"name": random::NAME, "version": random::VERSION},
                            {"name": FirstOfGroups::NAME, "version": FirstOfGroups::VERSION},
                        ]),
                    ),
                ];
                Err(Problem::new("run.policy_unknown", &params))
            }
        }
    }
}

/// A count that is a fixed number of cards and, beside them, the cards of a group among
/// `draws` cards drawn from a sheet of `population` that holds `successes` of the group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Closed {
    fixed: u32,
    population: u32,
    successes: u32,
    draws: u32,
}

impl Closed {
    /// The chance of exactly `count` cards, or of that many or more.
    fn chance(&self, count: u32, or_more: bool) -> Result<Exact, Problem> {
        let drawn = count.saturating_sub(self.fixed);
        // Fewer than the fixed cards are never held, nor more than them and every draw.
        if drawn > self.draws || (count < self.fixed && !or_more) {
            return Ok(Exact {
                numerator: "0".to_owned(),
                denominator: "1".to_owned(),
                value: 0.0,
            });
        }
        let odds = draw(self.population, self.successes, self.draws, drawn);
        let chance = if or_more { odds.at_least } else { odds.exactly };
        chance.ok_or_else(|| {
            let codes = odds.problems.iter().map(|problem| problem.code.as_str());
            core_refused(&codes.collect::<Vec<_>>())
        })
    }
}

impl<'a> Plan<'a> {
    /// The plan of a definition for a cube: its recipe, and for each of its items the
    /// groups the item is in, one bit to a group in the order of the groups' names. A pod
    /// the recipe cannot be relied on to deal is refused, and so is a policy there is not.
    pub fn new(draft: &'a Draft, recipe: Recipe, items: Vec<u32>) -> Result<Self, Problem> {
        let groups: Vec<String> = draft.groups.keys().cloned().collect();
        let policies = match &draft.pod {
            definition::Pod::Sealed { .. } => &[][..],
            definition::Pod::Draft { policies, .. } => policies,
        };
        let pickers = policies.iter();
        let pickers = pickers.map(|pick| Picker::named(pick, &groups, &items));
        Ok(Self {
            draft,
            pod: Pod::new(recipe, draft.pod.seats(), draft.pod.packs()).map_err(|reason| {
                Problem::new("run.recipe_undealable", &[("reason", json!(reason))])
            })?,
            pickers: pickers.collect::<Result<_, _>>()?,
            groups,
            items,
        })
    }

    /// How many of some cards are in a group.
    fn held(&self, cards: &[u32], group: usize) -> u32 {
        let in_group = |card: &&u32| self.items[**card as usize] >> group & 1 == 1;
        cards.iter().filter(in_group).count() as u32
    }

    // The counters, in two blocks: for each group, each count of its cards in the lone
    // pack; and for each seat, each group, and each count asked of a pool, whether the
    // pool holds that many.
    fn pack(&self, group: usize, count: u32) -> usize {
        group * (self.pod.recipe().pack_size() as usize + 1) + count as usize
    }

    fn pool(&self, seat: usize, group: usize, asked: usize) -> usize {
        let asks = self.draft.at_least.len();
        self.pack(self.groups.len(), 0) + (seat * self.groups.len() + group) * asks + asked
    }

    /// Deal the pods and return the counters.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        let groups = self.groups.len();
        let player = || {
            let (mut pod, mut pickers) = (self.pod.clone(), self.pickers.clone());
            let mut randoms: Vec<Random> = Vec::new();
            move |index: u64, counters: &mut [u64]| {
                let mut stream = Stream::new(seed, Use::Games, index);
                let pack = pod.pack(&mut stream);
                for group in 0..groups {
                    counters[self.pack(group, self.held(pack, group))] += 1;
                }
                match self.draft.pod {
                    definition::Pod::Sealed { .. } => pod.sealed(&mut stream),
                    definition::Pod::Draft { .. } => {
                        randoms.clear();
                        randoms.extend(
                            (0..)
                                .zip(&pickers)
                                .map(|(seat, _)| random::seat(seed, index, seat)),
                        );
                        let seats = pickers.iter_mut().zip(&mut randoms);
                        let seats = seats.map(|(picker, random)| match picker {
                            Picker::Random => random as &mut dyn Chooser<Seat>,
                            Picker::FirstOfGroups(policy) => policy,
                        });
                        pod.draft(&mut stream, &mut Seats(seats.collect()));
                    }
                }
                for (seat, seated) in pod.seats().iter().enumerate() {
                    for group in 0..groups {
                        let held = self.held(&seated.pool, group);
                        for (asked, count) in self.draft.at_least.iter().enumerate() {
                            counters[self.pool(seat, group, asked)] += u64::from(held >= *count);
                        }
                    }
                }
            }
        };
        count(
            games,
            threads,
            self.pool(self.pod.seats().len(), 0, 0),
            player,
        )
    }

    /// The cards a pack takes from each sheet, when no slot chooses between sheets.
    fn taken(&self) -> Option<Vec<u32>> {
        let recipe = self.pod.recipe();
        let mut taken = vec![0; recipe.sheets.len()];
        for slot in recipe.slots.iter().filter(|slot| slot.count > 0) {
            let mut weighted = slot.sheets.iter().filter(|weighted| weighted.weight > 0);
            let only = weighted.next()?.sheet;
            if weighted.any(|other| other.sheet != only) {
                return None;
            }
            taken[only] += slot.count;
        }
        Some(taken)
    }

    /// The closed form of a group's count among the cards of `packs` packs, if it has one.
    fn closed(&self, group: usize, packs: u32) -> Option<Closed> {
        let mut closed = Closed::default();
        for (sheet, taken) in self.pod.recipe().sheets.iter().zip(self.taken()?) {
            let cards = sheet.cards.len() as u32;
            let (held, drawn) = (self.held(&sheet.cards, group), packs * taken);
            if drawn > 0 && held == cards {
                closed.fixed += drawn;
            } else if drawn > 0 && held > 0 {
                if closed.draws > 0 {
                    return None;
                }
                closed = Closed {
                    population: cards,
                    successes: held,
                    draws: drawn,
                    ..closed
                };
            }
        }
        Some(closed)
    }

    /// The closed form of a group's count in a seat's pool, if it has one.
    fn pool_closed(&self, group: usize) -> Option<Closed> {
        let recipe = self.pod.recipe();
        let taken = self.taken()?;
        let dealt = recipe.sheets.iter().zip(&taken);
        let dealt = dealt
            .filter(|(_, taken)| **taken > 0)
            .map(|(sheet, _)| sheet);
        let voucher = |card: &u32| recipe.vouchers.iter().any(|voucher| voucher.item == *card);
        if dealt.clone().any(|sheet| sheet.cards.iter().any(voucher)) {
            return None;
        }
        let blind = self
            .pickers
            .iter()
            .all(|picker| matches!(picker, Picker::Random));
        let drafted = matches!(self.draft.pod, definition::Pod::Draft { .. });
        if drafted && (!blind || dealt.count() != 1) {
            return None;
        }
        self.closed(group, self.pod.packs())
    }

    /// The estimates the counters give, each beside its exact value where it has one.
    pub fn rows(&self, counters: &[u64], games: u64) -> Result<Vec<Row>, Problem> {
        let mut rows = Vec::new();
        for (group, name) in self.groups.iter().enumerate() {
            let closed = self.closed(group, 1);
            for count in 0..=self.pod.recipe().pack_size() {
                let exact = closed
                    .map(|closed| closed.chance(count, false))
                    .transpose()?;
                let held = counters[self.pack(group, count)];
                let row = Row::share("pack_exactly", name, held, games).of(count);
                rows.push(row.against(exact.as_ref()));
            }
        }
        for (group, name) in self.groups.iter().enumerate() {
            let closed = self.pool_closed(group);
            for seat in 0..self.pod.seats().len() {
                for (asked, count) in self.draft.at_least.iter().enumerate() {
                    let exact = closed
                        .map(|closed| closed.chance(*count, true))
                        .transpose()?;
                    let held = counters[self.pool(seat, group, asked)];
                    let row = Row::share("pool_at_least", name, held, games);
                    rows.push(row.at(seat as u32).of(*count).against(exact.as_ref()));
                }
            }
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use riffle_engine::draft::{Sheet, Slot, Voucher, Weighted};

    use super::*;
    use crate::exact::{Checks, check};

    const GAMES: u64 = 200_000;
    const SEED: u64 = 20_261_202;
    /// The groups a seat that picks at random prefers.
    const RANDOM: &[&str] = &[];

    fn slot(count: u32, sheets: &[(usize, u32)]) -> Slot {
        let weighted = |(sheet, weight): &(usize, u32)| Weighted {
            sheet: *sheet,
            weight: *weight,
        };
        Slot {
            count,
            sheets: sheets.iter().map(weighted).collect(),
        }
    }

    /// A recipe whose sheets hold the items numbered from one bound to the next, each
    /// item once.
    fn recipe(bounds: &[u32], slots: Vec<Slot>) -> Recipe {
        let sheet = |ends: &[u32]| Sheet {
            name: format!("sheet from {}", ends[0]),
            cards: (ends[0]..ends[1]).collect(),
        };
        Recipe {
            sheets: bounds.windows(2).map(sheet).collect(),
            slots,
            vouchers: Vec::new(),
        }
    }

    /// The groups `a`, `b`, and `c` hold the items whose numbers are in their ranges.
    fn items(count: u32, groups: [std::ops::Range<u32>; 3]) -> Vec<u32> {
        let bits = |item: u32| {
            (0..)
                .zip(&groups)
                .map(move |(bit, group)| u32::from(group.contains(&item)) << bit)
        };
        (0..count).map(|item| bits(item).sum()).collect()
    }

    fn definition(pod: definition::Pod) -> Draft {
        Draft {
            recipe: String::new(),
            pod,
            groups: ["a", "b", "c"]
                .map(|name| (name.to_owned(), String::new()))
                .into(),
            at_least: vec![1, 3, 5],
        }
    }

    fn sealed(seats: u32, packs: u32) -> Draft {
        definition(definition::Pod::Sealed { seats, packs })
    }

    fn drafted(rounds: u32, policies: &[&[&str]]) -> Draft {
        let pick = |groups: &&[&str]| Pick {
            name: if groups.is_empty() {
                random::NAME
            } else {
                FirstOfGroups::NAME
            }
            .to_owned(),
            version: "1".to_owned(),
            groups: groups.iter().map(|group| (*group).to_owned()).collect(),
        };
        definition(definition::Pod::Draft {
            rounds,
            policies: policies.iter().map(pick).collect(),
        })
    }

    /// A sheet of 12 lands and a sheet of 48 spells, in packs of a land and four spells.
    /// Group `a` is the lands, `b` is 18 of the spells, and `c` is the lands and 10 spells.
    fn lands_and_spells(spells_in_b: u32) -> (Recipe, Vec<u32>) {
        (
            recipe(&[0, 12, 60], vec![slot(1, &[(0, 1)]), slot(4, &[(1, 1)])]),
            items(60, [0..12, 12..12 + spells_in_b, 0..22]),
        )
    }

    /// One sheet of 40 cards in packs of five: 15 cards in `a`, 9 in `b`, and all in `c`.
    fn one_sheet(in_a: u32) -> (Recipe, Vec<u32>) {
        (
            recipe(&[0, 40], vec![slot(5, &[(0, 1)])]),
            items(40, [0..in_a, 10..19, 0..40]),
        )
    }

    fn judged(played: &Plan, exact: &Plan) -> (Vec<Row>, Checks) {
        let mut rows = exact.rows(&played.tally(SEED, GAMES, 4), GAMES).unwrap();
        let checks = check(&mut rows);
        (rows, checks)
    }

    fn exact<'a>(rows: &'a [Row], statistic: &str, subject: &str) -> Vec<&'a Row> {
        let about = |row: &&Row| row.statistic == statistic && row.subject == subject;
        rows.iter()
            .filter(about)
            .filter(|row| row.exact_value.is_some())
            .collect()
    }

    #[test]
    fn the_exact_values_lie_in_the_intervals_as_often_as_the_level_allows() {
        let (sealed, four_random) = (sealed(4, 2), drafted(2, &[RANDOM; 4]));
        let (two_sheets, groups) = lands_and_spells(18);
        let (sheet, in_sheet) = one_sheet(15);
        let plans = [
            ("sealed", Plan::new(&sealed, two_sheets, groups).unwrap()),
            ("drafted", Plan::new(&four_random, sheet, in_sheet).unwrap()),
        ];
        for (name, plan) in plans {
            let (rows, checks) = judged(&plan, &plan);
            for row in rows.iter().filter(|row| row.within == Some(false)) {
                println!(
                    "outside: {}; the exact value is {:?}",
                    row.sentence(),
                    row.exact_value
                );
            }
            println!(
                "{name}: {} estimates with an exact value, {} outside their intervals, {} allowed, and {} certain",
                checks.checked, checks.outside, checks.allowed, checks.certain
            );
            assert!(rows.iter().all(|row| row.exact_value.is_some()), "{name}");
            assert!(checks.checked >= 30 && checks.passed, "{name}: {checks:?}");
            assert!(
                checks.certain >= 9 && checks.certain_wrong == 0,
                "{name}: {checks:?}"
            );
        }
    }

    #[test]
    fn exact_values_for_another_cube_fail_the_check() {
        // The same pods, set beside the exact values of a cube with three more cards in
        // one of its groups.
        let (sealed, four_random) = (sealed(4, 2), drafted(2, &[RANDOM; 4]));
        let plan = |draft, (recipe, items)| Plan::new(draft, recipe, items).unwrap();
        let pairs = [
            (
                plan(&sealed, lands_and_spells(18)),
                plan(&sealed, lands_and_spells(21)),
            ),
            (
                plan(&four_random, one_sheet(15)),
                plan(&four_random, one_sheet(18)),
            ),
        ];
        for (played, other) in pairs {
            let (_, checks) = judged(&played, &other);
            assert!(
                !checks.passed && checks.outside > checks.allowed,
                "{checks:?}"
            );
        }
    }

    #[test]
    fn the_counters_do_not_depend_on_the_number_of_threads() {
        let draft = drafted(2, &[RANDOM, &["b", "a"], RANDOM, &["a"]]);
        let (recipe, items) = one_sheet(15);
        let plan = Plan::new(&draft, recipe, items).unwrap();
        let one = plan.tally(7, 3000, 1);
        assert_eq!(one, plan.tally(7, 3000, 3));
        assert_eq!(one, plan.tally(7, 3000, 16));
        assert_ne!(one, plan.tally(8, 3000, 1));
    }

    #[test]
    fn a_count_fixed_by_the_recipe_is_certain() {
        let sealed = sealed(4, 2);
        let (recipe, items) = lands_and_spells(18);
        let plan = Plan::new(&sealed, recipe, items).unwrap();
        let rows = plan.rows(&plan.tally(1, 100, 2), 100).unwrap();
        // A pack holds one land, and a pool of two packs holds two.
        let values = |statistic| -> Vec<(Option<u32>, Option<f64>, Option<f64>)> {
            let rows = exact(&rows, statistic, "a").into_iter();
            rows.filter(|row| row.turn.is_none_or(|seat| seat == 3))
                .map(|row| (row.count, row.value, row.exact_value))
                .collect()
        };
        let (never, always) = (Some(0.0), Some(1.0));
        assert_eq!(
            values("pack_exactly"),
            [0, 1, 2, 3, 4, 5].map(|count| (
                Some(count),
                if count == 1 { always } else { never },
                if count == 1 { always } else { never }
            ))
        );
        assert_eq!(
            values("pool_at_least"),
            [
                (Some(1), always, always),
                (Some(3), never, never),
                (Some(5), never, never)
            ]
        );
    }

    #[test]
    fn only_a_count_with_a_closed_form_has_an_exact_value() {
        let has = |draft: &Draft, recipe: Recipe, items: Vec<u32>| {
            let plan = Plan::new(draft, recipe, items).unwrap();
            let rows = plan.rows(&plan.tally(1, 10, 1), 10).unwrap();
            ["pack_exactly", "pool_at_least"].map(|statistic| {
                ["a", "b", "c"].map(|group| !exact(&rows, statistic, group).is_empty())
            })
        };
        let (sealed, four_random) = (sealed(4, 2), drafted(2, &[RANDOM; 4]));
        let (two_sheets, groups) = lands_and_spells(18);
        let (sheet, in_sheet) = one_sheet(15);
        let (all, none) = ([true; 3], [false; 3]);

        assert_eq!(has(&sealed, two_sheets.clone(), groups.clone()), [all, all]);
        assert_eq!(
            has(&four_random, sheet.clone(), in_sheet.clone()),
            [all, all]
        );

        // A seat that picks by what the cards are: no pool is a fair draw any longer.
        let one_wants_a = drafted(2, &[RANDOM, RANDOM, RANDOM, &["a"]]);
        assert_eq!(
            has(&one_wants_a, sheet.clone(), in_sheet.clone()),
            [all, none]
        );

        // Drafted from two sheets, the share of a pool that comes from each varies.
        assert_eq!(
            has(&four_random, two_sheets.clone(), groups.clone()),
            [all, none]
        );

        // A group with some of the cards of both sheets is a sum of two draws.
        let on_both = items(60, [6..30, 0..12, 12..60]);
        assert_eq!(
            has(&sealed, two_sheets.clone(), on_both),
            [[false, true, true], [false, true, true]]
        );

        // A slot that chooses between the sheets gives a mixture of draws.
        let mut weighted = two_sheets.clone();
        weighted.slots = vec![slot(1, &[(0, 1), (1, 3)])];
        assert_eq!(has(&sealed, weighted, groups.clone()), [none, none]);

        // A voucher in the packs is counted as itself in a pack and exchanged in a pool.
        let mut vouchers = two_sheets;
        vouchers.vouchers = vec![Voucher { item: 0, opens: 1 }];
        assert_eq!(has(&sealed, vouchers, groups), [all, none]);
    }

    #[test]
    fn a_seat_that_takes_a_group_first_leaves_the_others_less_of_it() {
        let draft = drafted(2, &[RANDOM, RANDOM, RANDOM, &["a"]]);
        let (recipe, items) = one_sheet(15);
        let plan = Plan::new(&draft, recipe.clone(), items.clone()).unwrap();
        let four_random = drafted(2, &[RANDOM; 4]);
        let fair = Plan::new(&four_random, recipe, items).unwrap();
        // The pods of the seat that wants `a`, beside the exact values of a fair draw.
        let (rows, checks) = judged(&plan, &fair);
        assert!(!checks.passed, "{checks:?}");
        let pools = exact(&rows, "pool_at_least", "a");
        let three = |seat| {
            let asked = |row: &&&Row| row.turn == Some(seat) && row.count == Some(3);
            let row = pools.iter().find(asked).expect("the count was asked");
            (row.interval_low, row.interval_high, row.exact_value)
        };
        for seat in 0..3 {
            let (_, high, fair) = three(seat);
            assert!(
                high < fair,
                "seat {seat} holds three less often than by a fair draw"
            );
        }
        let (low, _, fair) = three(3);
        assert!(
            low > fair,
            "the seat that wants them holds three more often"
        );
    }

    #[test]
    fn a_seat_that_picks_at_random_picks_afresh_in_each_pod() {
        // A pack's first card is its land. Two seats that took the same places of their
        // packs in every pod would split the two lands the same way every time.
        let draft = drafted(1, &[RANDOM; 2]);
        let (recipe, items) = lands_and_spells(18);
        let plan = Plan::new(&draft, recipe, items).unwrap();
        let rows = plan.rows(&plan.tally(SEED, 2000, 2), 2000).unwrap();
        let lands = rows.iter().filter(|row| row.statistic == "pool_at_least");
        let lands = lands.filter(|row| row.subject == "a" && row.count == Some(1));
        let shares: Vec<f64> = lands.filter_map(|row| row.value).collect();
        assert_eq!(shares.len(), 2);
        assert!(
            shares.iter().all(|share| (0.5..0.95).contains(share)),
            "{shares:?}"
        );
    }

    #[test]
    fn a_policy_that_is_not_defined_is_refused() {
        let refused = |name: &str, version: &str, groups: &[&str]| {
            let mut draft = drafted(2, &[RANDOM; 4]);
            let definition::Pod::Draft { policies, .. } = &mut draft.pod else {
                unreachable!()
            };
            policies[0] = Pick {
                name: name.to_owned(),
                version: version.to_owned(),
                groups: groups.iter().map(|group| (*group).to_owned()).collect(),
            };
            let (recipe, items) = one_sheet(15);
            Plan::new(&draft, recipe, items).err()
        };
        let code =
            |name, version, groups| refused(name, version, groups).map(|problem| problem.code);
        assert_eq!(code("random", "1", &[]), None);
        assert_eq!(code("first-of-groups", "1", &["c", "a"]), None);
        let unknown = refused("rare-first", "1", &[]).expect("there is no such policy");
        assert_eq!(
            (unknown.code, &unknown.params["name"]),
            ("run.policy_unknown", &json!("rare-first"))
        );
        assert_eq!(code("random", "2", &[]), Some("run.policy_unknown"));
        assert_eq!(
            code("random", "1", &["a"]),
            Some("run.policy_takes_no_groups")
        );
        let undefined = refused("first-of-groups", "1", &["a", "d"]).expect("d is not a group");
        assert_eq!(
            (undefined.code, &undefined.params["group"]),
            ("run.group_undefined", &json!("d"))
        );
    }
}
