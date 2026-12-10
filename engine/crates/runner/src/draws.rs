//! Opening hands and draws, with no game played.
//!
//! Each game shuffles the deck and looks at its top cards: the opening hand, and the
//! cards seen by each turn. Cards are told apart only by the groups they belong to. Each
//! look of a mulligan rule is a fresh shuffle. Every statistic here has a closed form, so
//! every row carries the core's exact value.

use riffle_core_math::{cards_seen, draw, draw_table, mulligans};
use riffle_engine::rng::Stream;

use riffle_engine::Problem;

use crate::definition::Draws;
use crate::groups::held;
use crate::results::Row;
use crate::run::core_refused;
use crate::tally::count;

/// What is counted, worked out from the definition and the list.
pub(crate) struct Plan<'a> {
    pub draws: &'a Draws,
    /// The cards of an opening hand: the definition's, or the game's own.
    pub hand: u32,
    /// Each group's name and how many of the deck's cards are in it, in name order.
    pub groups: Vec<(String, u32)>,
    /// For each card of the deck, the groups it is in, as one bit to a group.
    pub cards: Vec<u32>,
    /// The place of the mulligan rule's group among the groups.
    pub mulligan: Option<usize>,
}

impl Plan<'_> {
    fn population(&self) -> u32 {
        riffle_engine::saturate(self.cards.len())
    }

    /// The turns looked at after the opening hand.
    fn turns(&self) -> u32 {
        self.draws.turns.unwrap_or(0)
    }

    fn seen(&self, turn: u32) -> u32 {
        cards_seen(self.hand, turn, self.draws.on_the_play).min(self.population())
    }

    fn looks(&self) -> &[riffle_core_api::Look] {
        self.draws.mulligan.as_ref().map_or(&[], |rule| &rule.looks)
    }

    // The counters, in three blocks: for each group, each count in the opening hand; for
    // each group, each turn and each count from 1 to the turn's number; and for each look,
    // whether it was reached and whether it was kept.
    fn opening(&self, group: usize, count: u32) -> usize {
        group * (self.hand as usize + 1) + count as usize
    }

    fn by_turn(&self, group: usize, turn: u32, count: u32) -> usize {
        let turns = self.turns() as usize;
        let before = (turn as usize - 1) * turn as usize / 2;
        self.opening(self.groups.len(), 0)
            + group * (turns * (turns + 1) / 2)
            + before
            + count as usize
            - 1
    }

    fn look(&self, look: usize, kept: bool) -> usize {
        self.by_turn(self.groups.len(), 1, 1) + 2 * look + usize::from(kept)
    }

    /// Play the games and return the counters.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        let hand = self.hand.min(self.population()) as usize;
        let deepest = self.seen(self.turns()) as usize;
        let player = || {
            let mut deck = self.cards.clone();
            move |index: u64, counters: &mut [u64]| {
                let mut stream = Stream::game(seed, index);
                deck.copy_from_slice(&self.cards);
                stream.shuffle_first(&mut deck, deepest.max(hand));
                for group in 0..self.groups.len() {
                    counters[self.opening(group, held(&deck[..hand], group))] += 1;
                    for turn in 1..=self.turns() {
                        let seen = held(&deck[..self.seen(turn) as usize], group);
                        for count in 1..=seen.min(turn) {
                            counters[self.by_turn(group, turn, count)] += 1;
                        }
                    }
                }
                for (number, look) in self.looks().iter().enumerate() {
                    let cards = look.cards.min(self.population()) as usize;
                    deck.copy_from_slice(&self.cards);
                    stream.shuffle_first(&mut deck, cards);
                    let wanted = held(&deck[..cards], self.mulligan.unwrap_or(0));
                    counters[self.look(number, false)] += 1;
                    if (look.keep_at_least..=look.keep_at_most).contains(&wanted) {
                        counters[self.look(number, true)] += 1;
                        break;
                    }
                }
            }
        };
        count(games, threads, self.look(self.looks().len(), false), player)
    }

    /// The estimates the counters give, each beside its exact value.
    pub fn rows(&self, counters: &[u64], games: u64) -> Result<Vec<Row>, Problem> {
        let population = self.population();
        let refused = |problems: &[riffle_core_api::Problem]| {
            problems.first().map_or(Ok(()), |problem| {
                Err(core_refused(&[problem.code.as_str()]))
            })
        };
        let share =
            |statistic, subject: &str, successes| Row::share(statistic, subject, successes, games);
        let mut rows = Vec::new();
        for (group, (name, size)) in self.groups.iter().enumerate() {
            let hand = self.hand.min(population);
            let table = draw_table(population, *size, hand);
            refused(&table.problems)?;
            for (count, exact) in (0..).zip(&table.chances) {
                let row = share("opening_hand", name, counters[self.opening(group, count)]);
                rows.push(row.of(count).against(Some(exact)));
            }
            for turn in 1..=self.turns() {
                let seen = self.seen(turn);
                for count in 1..=turn.min(*size).min(seen) {
                    let odds = draw(population, *size, seen, count);
                    refused(&odds.problems)?;
                    let row = share(
                        "seen_by_turn",
                        name,
                        counters[self.by_turn(group, turn, count)],
                    );
                    rows.push(row.at(turn).of(count).against(odds.at_least.as_ref()));
                }
            }
        }
        if let (Some(group), Some(rule)) = (self.mulligan, &self.draws.mulligan) {
            let (name, size) = &self.groups[group];
            let table = mulligans(population, *size, &rule.looks);
            refused(&table.problems)?;
            let mut kept_by_now = 0;
            for (number, exact) in table.looks.iter().enumerate() {
                let (reached, kept) = (
                    counters[self.look(number, false)],
                    counters[self.look(number, true)],
                );
                kept_by_now += kept;
                let parts = [
                    ("mulligan_reached", reached, &exact.reached),
                    ("mulligan_kept", kept, &exact.kept),
                    ("mulligan_kept_by_now", kept_by_now, &exact.kept_by_now),
                ];
                let look = riffle_engine::saturate(number + 1);
                rows.extend(parts.map(|(statistic, successes, exact)| {
                    share(statistic, name, successes)
                        .at(look)
                        .against(Some(exact))
                }));
            }
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use riffle_core_api::Look;

    use super::*;
    use crate::definition::Mulligan;
    use crate::exact::check;

    /// A deck of 60 with 24 lands, 4 of them also in a second group with 4 other cards.
    fn deck() -> Vec<u32> {
        let mut cards = vec![0b01; 20];
        cards.extend([0b11; 4]);
        cards.extend([0b10; 4]);
        cards.extend([0; 32]);
        cards
    }

    fn draws() -> Draws {
        let look = |keep_at_least, keep_at_most| Look {
            cards: 7,
            keep_at_least,
            keep_at_most,
        };
        Draws {
            hand: Some(7),
            turns: Some(6),
            on_the_play: true,
            groups: BTreeMap::new(),
            mulligan: Some(Mulligan {
                group: "lands".to_owned(),
                looks: vec![look(2, 5), look(2, 5), look(1, 5), look(0, 7)],
            }),
        }
    }

    fn plan(draws: &Draws, lands: u32) -> Plan<'_> {
        Plan {
            draws,
            hand: 7,
            groups: vec![("lands".to_owned(), lands), ("pair".to_owned(), 8)],
            cards: deck(),
            mulligan: Some(0),
        }
    }

    #[test]
    fn the_exact_values_lie_in_the_intervals_as_often_as_the_level_allows() {
        let draws = draws();
        let plan = plan(&draws, 24);
        let games = 200_000;
        let mut rows = plan.rows(&plan.tally(20_261_202, games, 4), games).unwrap();
        let checks = check(&mut rows);
        for row in rows.iter().filter(|row| row.within == Some(false)) {
            println!(
                "outside: {}; the exact value is {:?}",
                row.sentence(),
                row.exact_value
            );
        }
        println!(
            "{} estimates with an exact value, {} outside their intervals, {} allowed",
            checks.checked, checks.outside, checks.allowed
        );
        assert!(checks.checked > 60 && checks.passed, "{checks:?}");
        // Every look is reached or not, so the first is certain; the last keeps anything.
        assert_eq!(checks.certain, 2);
        assert_eq!(checks.certain_wrong, 0);
    }

    #[test]
    fn exact_values_for_another_deck_fail_the_check() {
        // The same games, set beside the exact values of a deck with one more land.
        let draws = draws();
        let (played, other) = (plan(&draws, 24), plan(&draws, 25));
        let games = 200_000;
        let mut rows = other
            .rows(&played.tally(20_261_202, games, 4), games)
            .unwrap();
        let checks = check(&mut rows);
        assert!(
            !checks.passed && checks.outside > checks.allowed,
            "{checks:?}"
        );
    }

    #[test]
    fn the_counters_do_not_depend_on_the_number_of_threads() {
        let draws = draws();
        let plan = plan(&draws, 24);
        let one = plan.tally(7, 5000, 1);
        assert_eq!(one, plan.tally(7, 5000, 3));
        assert_eq!(one, plan.tally(7, 5000, 16));
        assert_ne!(one, plan.tally(8, 5000, 1));
    }

    #[test]
    fn a_deck_of_one_kind_gives_certain_answers() {
        let draws = Draws {
            mulligan: None,
            ..draws()
        };
        let plan = Plan {
            draws: &draws,
            hand: 7,
            groups: vec![("all".to_owned(), 40)],
            cards: vec![1; 40],
            mulligan: None,
        };
        let rows = plan.rows(&plan.tally(1, 100, 2), 100).unwrap();
        let seven = rows
            .iter()
            .find(|row| row.statistic == "opening_hand" && row.count == Some(7))
            .unwrap();
        assert_eq!(
            (seven.successes, seven.value, seven.exact_value),
            (Some(100), Some(1.0), Some(1.0))
        );
        assert!(
            rows.iter()
                .filter(|row| row.statistic == "seen_by_turn")
                .all(|row| row.successes == Some(100))
        );
    }
}
