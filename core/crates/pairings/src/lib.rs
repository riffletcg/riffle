//! An event's standings, its next round paired by the Swiss system, and each player's chance
//! of making its cut ([`cut_odds`]), by the game's scoring ([`scoring`]).
//!
//! Players are ranked by the scoring's points, then by each of its tiebreakers in turn, each
//! read to nine decimal places. Players still level share a place, and are listed by id. A
//! scoring whose last tiebreaker is random draws each player's number from the seed given,
//! so every reader of an event sees the same order. A player's tables are read in the order
//! given, which is the order of the rounds, so their first table is their first round.
//!
//! A round pairs no two players who have met, whenever that can be done. Each player, from
//! the top, is paired with the nearest player below them whom they have not met and with
//! whom everyone left can still be paired without a rematch. With an odd number of players,
//! the bye goes to the lowest ranked who has not had one and without whom the rest can be
//! paired so; when everyone has had a bye, to the lowest ranked without whom they can.
//!
//! When no round without a rematch exists, or finding one would take more than [`SEARCH`]
//! tries, each player from the top is paired with the next player below them they have not
//! met, or with the next one regardless when they have met everyone left, and the bye goes
//! to the lowest ranked who has not had one, or to the lowest ranked.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cut;
mod scoring;
mod tally;

use std::cmp::Ordering;
use std::collections::BTreeSet;

use riffle_core_api::{Pairing, PlayedTable, Round, Scoring, Stamp, Standing, Standings, saturate};

pub use cut::{EXACT, RUNS, cut_odds};
pub use scoring::{recommended_plan, scoring};

use tally::{Entrants, order};

/// The most partners the search for a round without a rematch tries before it pairs by the
/// plain rule, so that a round of any size is paired at once.
pub const SEARCH: u32 = 100_000;

/// The places of the players given that follow from the tables played, best first, by a
/// game's scoring; the seed draws the numbers of a random tiebreaker.
///
/// A table whose result is not recorded counts for no one, and a player at a table who is
/// not among those given is not placed but still counts as an opponent.
pub fn standings(
    players: &[String],
    tables: &[PlayedTable],
    scoring: &Scoring,
    seed: u32,
) -> Standings {
    let problems = scoring::problems(scoring, "/scoring");
    Standings {
        stamp: Stamp::default(),
        standings: if problems.is_empty() {
            ranked(players, tables, scoring, seed)
        } else {
            Vec::new()
        },
        problems,
    }
}

/// The tables of the next round for the players given, after the tables played, ranked by
/// a game's scoring; the seed draws the numbers of a random tiebreaker. A table whose
/// result is not recorded still counts as a meeting.
pub fn pair_round(
    players: &[String],
    tables: &[PlayedTable],
    scoring: &Scoring,
    seed: u32,
) -> Round {
    let problems = scoring::problems(scoring, "/scoring");
    if !problems.is_empty() {
        return Round {
            stamp: Stamp::default(),
            tables: Vec::new(),
            problems,
        };
    }
    let ranked = ranked(players, tables, scoring, seed);
    let order: Vec<&str> = ranked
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
    let have_met = |one: &str, other: &str| met.contains(&(one.min(other), one.max(other)));
    let had_bye = |player: &str| byes.contains(player);
    let (bye, paired) = pair(&order, &had_bye, &have_met);
    let mut round: Vec<Pairing> = paired
        .into_iter()
        .map(|(first, second)| Pairing {
            first: first.to_owned(),
            second: Some(second.to_owned()),
        })
        .collect();
    round.extend(bye.map(|player| Pairing {
        first: player.to_owned(),
        second: None,
    }));
    Round {
        stamp: Stamp::default(),
        tables: round,
        problems,
    }
}

/// A round's pairs, best first, and the player who has the bye.
pub(crate) type Paired<T> = (Option<T>, Vec<(T, T)>);

/// The round the module's rule gives the players, ranked best first, who have had a bye,
/// and who have met whom.
pub(crate) fn pair<T: Copy + PartialEq>(
    order: &[T],
    had_bye: &dyn Fn(T) -> bool,
    met: &dyn Fn(T, T) -> bool,
) -> Paired<T> {
    let mut tries = SEARCH;
    without_rematch(order, had_bye, met, &mut tries).unwrap_or_else(|| plainly(order, had_bye, met))
}

/// The players who may have the bye, in the order they are offered it: the lowest ranked
/// who has not had one first, or, when everyone has had one, the lowest ranked first.
fn bye_order<T: Copy>(order: &[T], had_bye: &dyn Fn(T) -> bool) -> Vec<T> {
    let fresh: Vec<T> = order
        .iter()
        .rev()
        .copied()
        .filter(|player| !had_bye(*player))
        .collect();
    if fresh.is_empty() {
        order.iter().rev().copied().collect()
    } else {
        fresh
    }
}

/// The round with no rematch that the module's rule gives, or none when there is none or
/// the tries run out.
fn without_rematch<T: Copy + PartialEq>(
    order: &[T],
    had_bye: &dyn Fn(T) -> bool,
    met: &dyn Fn(T, T) -> bool,
    tries: &mut u32,
) -> Option<Paired<T>> {
    if order.len().is_multiple_of(2) {
        return pair_off(order, met, tries).map(|tables| (None, tables));
    }
    bye_order(order, had_bye).into_iter().find_map(|bye| {
        let rest: Vec<T> = order
            .iter()
            .copied()
            .filter(|player| *player != bye)
            .collect();
        pair_off(&rest, met, tries).map(|tables| (Some(bye), tables))
    })
}

/// The players paired off from the top, each with the nearest below them whom they have
/// not met and with whom the rest can be paired the same way; none when that cannot be done
/// or the tries run out.
fn pair_off<T: Copy>(
    waiting: &[T],
    met: &dyn Fn(T, T) -> bool,
    tries: &mut u32,
) -> Option<Vec<(T, T)>> {
    let Some((first, rest)) = waiting.split_first() else {
        return Some(Vec::new());
    };
    for (at, other) in rest.iter().enumerate() {
        if !met(*first, *other) && *tries > 0 {
            *tries -= 1;
            let mut left = rest.to_vec();
            left.remove(at);
            if let Some(mut tables) = pair_off(&left, met, tries) {
                tables.insert(0, (*first, *other));
                return Some(tables);
            }
        }
    }
    None
}

/// The round by the plain rule, which allows rematches.
fn plainly<T: Copy + PartialEq>(
    order: &[T],
    had_bye: &dyn Fn(T) -> bool,
    met: &dyn Fn(T, T) -> bool,
) -> Paired<T> {
    let mut waiting = order.to_vec();
    let bye = (waiting.len() % 2 == 1).then(|| {
        let bye = bye_order(order, had_bye)[0];
        waiting.retain(|player| *player != bye);
        bye
    });
    let mut paired = Vec::new();
    while !waiting.is_empty() {
        let first = waiting.remove(0);
        let place = waiting
            .iter()
            .position(|other| !met(first, *other))
            .unwrap_or(0);
        paired.push((first, waiting.remove(place)));
    }
    (bye, paired)
}

/// One player's side of a table whose result counts: a bye, or a match against an opponent
/// who is none when no longer known.
pub(crate) struct Played<'a> {
    pub(crate) player: &'a str,
    pub(crate) opponent: Option<&'a str>,
    /// Whether the player won (greater), drew (equal), or lost (less); a bye is won.
    pub(crate) outcome: Ordering,
    pub(crate) bye: bool,
    /// The games the player won, lost, and drew; none for a bye.
    pub(crate) games: (u32, u32, u32),
}

/// Each known player's side of every table whose result counts, in the order of the tables.
pub(crate) fn played(tables: &[PlayedTable]) -> Vec<Played<'_>> {
    let mut sides = Vec::new();
    for table in tables {
        let (first, second) = (table.first.as_deref(), table.second.as_deref());
        match (second, table.first_wins, table.second_wins) {
            (None, _, _) => sides.extend(first.map(|player| Played {
                player,
                opponent: None,
                outcome: Ordering::Greater,
                bye: true,
                games: (0, 0, 0),
            })),
            (Some(second), Some(first_wins), Some(second_wins)) => {
                let drawn = table.drawn_games;
                let side = |player, opponent, won: u32, lost: u32| Played {
                    player,
                    opponent,
                    outcome: won.cmp(&lost),
                    bye: false,
                    games: (won, lost, drawn),
                };
                sides.extend(first.map(|first| side(first, Some(second), first_wins, second_wins)));
                sides.push(side(second, first, second_wins, first_wins));
            }
            _ => {}
        }
    }
    sides
}

/// The places of the players given, best first, by the scoring.
fn ranked(
    players: &[String],
    tables: &[PlayedTable],
    scoring: &Scoring,
    seed: u32,
) -> Vec<Standing> {
    let entrants = Entrants::new(players, tables);
    let given = entrants.players.len();
    let tally = entrants.tally(tables, scoring);
    let seeded = Some((seed, entrants.players.as_slice()));
    let keys = tally.keys(scoring, given, seeded);
    let values = tally.tiebreakers(scoring, given, seeded);
    let mut standings: Vec<Standing> = Vec::new();
    let mut above: Option<usize> = None;
    for (at, player) in order(&keys).into_iter().enumerate() {
        let place = match (above, standings.last()) {
            (Some(above), Some(last)) if keys[above] == keys[player] => last.place,
            _ => saturate(at + 1),
        };
        above = Some(player);
        standings.push(Standing {
            player: entrants.players[player].clone(),
            place,
            points: tally.points[player],
            wins: tally.wins[player],
            losses: tally.losses[player],
            draws: tally.draws[player],
            tiebreakers: values[player].clone(),
        });
    }
    standings
}

/// SplitMix64's output function (Steele, Lea, and Flood, 2014).
pub(crate) fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
