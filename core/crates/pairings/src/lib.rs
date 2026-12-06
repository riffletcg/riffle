//! An event's standings, and its next round paired by the Swiss system.
//!
//! Players are ranked by points, three for a match won, one for a match drawn, and three for
//! a bye, and between equal points by their ids. Each, from the top, is paired with the next
//! player below them they have not met; a player who has met everyone left is paired with
//! the next one regardless. With an odd number of players, the lowest ranked who has not had
//! a bye sits the round out with one, or the lowest ranked when everyone has had one.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use riffle_core_api::{Pairing, PlayedTable, Round, Stamp, Standing, Standings};

/// Points for a match won, and for a bye.
pub const WIN: u32 = 3;
/// Points for a match drawn.
pub const DRAW: u32 = 1;

/// The places of the players given that follow from the tables played, best first.
///
/// A table whose result is not recorded counts for no one, and a player at a table who is
/// not among those given is not counted.
pub fn standings(players: &[String], tables: &[PlayedTable]) -> Standings {
    Standings {
        stamp: Stamp::new(None),
        standings: ranked(players, tables),
    }
}

/// The tables of the next round for the players given, after the tables played.
pub fn pair_round(players: &[String], tables: &[PlayedTable]) -> Round {
    let ranked = ranked(players, tables);
    let mut waiting: Vec<&str> = ranked
        .iter()
        .map(|standing| standing.player.as_str())
        .collect();
    let mut met = BTreeSet::new();
    let mut byes = BTreeSet::new();
    for table in tables {
        match (table.first.as_deref(), table.second.as_deref()) {
            (Some(first), Some(second)) => {
                met.insert((first.min(second), first.max(second)));
            }
            (Some(first), None) => {
                byes.insert(first);
            }
            _ => {}
        }
    }
    let mut bye = None;
    if waiting.len() % 2 == 1 {
        let place = waiting
            .iter()
            .rposition(|player| !byes.contains(player))
            .unwrap_or(waiting.len() - 1);
        bye = Some(waiting.remove(place));
    }
    let have_met = |one: &str, other: &str| met.contains(&(one.min(other), one.max(other)));
    let mut paired = Vec::new();
    while !waiting.is_empty() {
        let first = waiting.remove(0);
        let place = waiting
            .iter()
            .position(|other| !have_met(first, other))
            .unwrap_or(0);
        paired.push(Pairing {
            first: first.to_owned(),
            second: Some(waiting.remove(place).to_owned()),
        });
    }
    paired.extend(bye.map(|player| Pairing {
        first: player.to_owned(),
        second: None,
    }));
    Round {
        stamp: Stamp::new(None),
        tables: paired,
    }
}

/// The places of the players given, best first: by points, then by id.
fn ranked(players: &[String], tables: &[PlayedTable]) -> Vec<Standing> {
    let mut places: BTreeMap<&str, Standing> = players
        .iter()
        .map(|player| {
            let standing = Standing {
                player: player.clone(),
                points: 0,
                wins: 0,
                losses: 0,
                draws: 0,
            };
            (player.as_str(), standing)
        })
        .collect();
    let mut count = |player: Option<&String>, outcome: Ordering| {
        if let Some(place) = player.and_then(|player| places.get_mut(player.as_str())) {
            match outcome {
                Ordering::Greater => {
                    place.wins += 1;
                    place.points += WIN;
                }
                Ordering::Equal => {
                    place.draws += 1;
                    place.points += DRAW;
                }
                Ordering::Less => place.losses += 1,
            }
        }
    };
    for table in tables {
        match (&table.second, table.first_wins, table.second_wins) {
            (None, _, _) => count(table.first.as_ref(), Ordering::Greater),
            (Some(second), Some(first_wins), Some(second_wins)) => {
                count(table.first.as_ref(), first_wins.cmp(&second_wins));
                count(Some(second), second_wins.cmp(&first_wins));
            }
            _ => {}
        }
    }
    let mut ranked: Vec<Standing> = places.into_values().collect();
    ranked.sort_by(|one, other| {
        other
            .points
            .cmp(&one.points)
            .then_with(|| one.player.cmp(&other.player))
    });
    ranked
}
