//! A round pairs everyone once, and pairs no two players who have met whenever that can be
//! done, which the plain rule of pairing each player with the next they have not met misses.

use std::collections::BTreeSet;

use proptest::prelude::*;
use riffle_core_api::{PlayedTable, Round, Scoring};
use riffle_core_pairings::{pair_round, scoring};

fn played(first: &str, second: Option<&str>) -> PlayedTable {
    PlayedTable {
        first: Some(first.to_owned()),
        second: second.map(str::to_owned),
        first_wins: Some(1),
        second_wins: Some(0),
        drawn_games: 0,
    }
}

fn magic() -> Scoring {
    scoring("mtg").scoring.unwrap()
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|at| format!("p{at:02}")).collect()
}

fn pairs(round: &Round) -> Vec<(&str, Option<&str>)> {
    round
        .tables
        .iter()
        .map(|table| (table.first.as_str(), table.second.as_deref()))
        .collect()
}

fn rematches(round: &Round, tables: &[PlayedTable]) -> usize {
    let met: BTreeSet<(&str, &str)> = tables
        .iter()
        .filter_map(|table| Some((table.first.as_deref()?, table.second.as_deref()?)))
        .map(|(one, other)| (one.min(other), one.max(other)))
        .collect();
    let again = |(one, other): &(&str, Option<&str>)| {
        other.is_some_and(|other| met.contains(&(one.min(&other), one.max(&other))))
    };
    pairs(round).iter().filter(|pair| again(pair)).count()
}

/// Whether the players can be paired with no rematch, the bye going to one who may have it,
/// tried every way.
fn can_pair(players: &[&str], byes: &BTreeSet<&str>, met: &dyn Fn(&str, &str) -> bool) -> bool {
    fn off(waiting: &[&str], met: &dyn Fn(&str, &str) -> bool) -> bool {
        match waiting.split_first() {
            None => true,
            Some((first, rest)) => (0..rest.len()).any(|at| {
                let mut left = rest.to_vec();
                let other = left.remove(at);
                !met(first, other) && off(&left, met)
            }),
        }
    }
    if players.len().is_multiple_of(2) {
        return off(players, met);
    }
    let fresh: Vec<&str> = players
        .iter()
        .copied()
        .filter(|player| !byes.contains(player))
        .collect();
    let may = if fresh.is_empty() {
        players.to_vec()
    } else {
        fresh
    };
    may.iter().any(|bye| {
        let rest: Vec<&str> = players
            .iter()
            .copied()
            .filter(|player| player != bye)
            .collect();
        off(&rest, met)
    })
}

#[test]
fn a_round_with_no_rematch_is_found_where_pairing_each_with_the_next_misses_it() {
    // Nobody has won, so the order is by id; c and d have met. Pairing a with b first
    // would leave c to meet d again.
    let players = ["a", "b", "c", "d"].map(str::to_owned);
    let tables = [PlayedTable {
        first_wins: None,
        second_wins: None,
        ..played("c", Some("d"))
    }];
    let round = pair_round(&players, &tables, &magic(), 0);
    assert_eq!(pairs(&round), [("a", Some("c")), ("b", Some("d"))]);
}

#[test]
fn a_round_of_many_players_who_have_all_met_is_paired_at_once() {
    let players = names(60);
    let mut tables = Vec::new();
    for (at, one) in players.iter().enumerate() {
        for other in &players[at + 1..] {
            tables.push(played(one, Some(other)));
        }
    }
    let round = pair_round(&players, &tables, &magic(), 0);
    assert_eq!(round.tables.len(), 30);
}

prop_compose! {
    fn event()(count in 0_usize..=11)(
        count in Just(count),
        tables in prop::collection::vec((0..count.max(1), prop::option::of(0..count.max(1))), 0..30),
    ) -> (Vec<String>, Vec<PlayedTable>) {
        let players = names(count);
        let tables = tables
            .into_iter()
            .filter(|(one, other)| count > 0 && Some(*one) != *other)
            .map(|(one, other)| played(&players[one], other.map(|other| players[other].as_str())))
            .collect();
        (players, tables)
    }
}

proptest! {
    #[test]
    fn everyone_is_paired_once_and_only_the_odd_one_out_has_a_bye((players, tables) in event()) {
        let round = pair_round(&players, &tables, &magic(), 0);
        let mut seen: Vec<&str> = pairs(&round)
            .iter()
            .flat_map(|(first, second)| [Some(*first), *second])
            .flatten()
            .collect();
        seen.sort_unstable();
        let mut expected: Vec<&str> = players.iter().map(String::as_str).collect();
        expected.sort_unstable();
        prop_assert_eq!(seen, expected);
        let byes = pairs(&round).iter().filter(|(_, second)| second.is_none()).count();
        prop_assert_eq!(byes, players.len() % 2);
    }

    #[test]
    fn no_two_players_meet_again_when_a_round_can_avoid_it((players, tables) in event()) {
        let met: BTreeSet<(&str, &str)> = tables
            .iter()
            .filter_map(|table| Some((table.first.as_deref()?, table.second.as_deref()?)))
            .map(|(one, other)| (one.min(other), one.max(other)))
            .collect();
        let byes: BTreeSet<&str> = tables
            .iter()
            .filter(|table| table.second.is_none())
            .filter_map(|table| table.first.as_deref())
            .collect();
        let have_met = |one: &str, other: &str| met.contains(&(one.min(other), one.max(other)));
        let order: Vec<&str> = players.iter().map(String::as_str).collect();
        let round = pair_round(&players, &tables, &magic(), 0);
        if can_pair(&order, &byes, &have_met) {
            prop_assert_eq!(rematches(&round, &tables), 0);
        }
    }
}
