//! Where an event stands, by entrant, and the order its scoring gives: points, then each
//! tiebreaker in turn. Standings, the pairing of a round, and the odds of making the cut all
//! rank players here, so they always agree.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use riffle_core_api::{PlayedTable, Scoring, Tiebreaker};

/// The games a bye counts as won, where a bye counts as a match played.
pub(crate) const BYE_GAMES: u32 = 2;
/// The game points for a game won; a game drawn is worth one.
const GAME_WIN: u32 = 3;
/// A tiebreaker is read to nine decimal places.
const PLACES: f64 = 1e9;

/// The entrants of an event: the players given, each once, numbered in the order of their
/// ids, then everyone else at a table, numbered as they are met. Those others have left the
/// event; they are ranked no more but still count as opponents.
pub(crate) struct Entrants<'a> {
    /// The ids of the players given, in order: player `n` is entrant `n`.
    pub(crate) players: Vec<String>,
    pub(crate) numbers: BTreeMap<&'a str, usize>,
}

impl<'a> Entrants<'a> {
    pub(crate) fn new(players: &'a [String], tables: &'a [PlayedTable]) -> Self {
        let mut numbers: BTreeMap<&str, usize> =
            players.iter().map(|player| (player.as_str(), 0)).collect();
        let players: Vec<String> = numbers.keys().map(|player| (*player).to_owned()).collect();
        for (number, player) in numbers.values_mut().enumerate() {
            *player = number;
        }
        for player in tables
            .iter()
            .flat_map(|table| [&table.first, &table.second])
        {
            if let Some(player) = player.as_deref() {
                let next = numbers.len();
                numbers.entry(player).or_insert(next);
            }
        }
        Self { players, numbers }
    }

    /// Where the event stands after the tables given whose results are recorded.
    pub(crate) fn tally(&self, tables: &[PlayedTable], scoring: &Scoring) -> Tally {
        let mut tally = Tally::new(self.numbers.len());
        for side in crate::played(tables) {
            let opponent = side.opponent.map(|opponent| self.numbers[opponent]);
            let result = Side {
                opponent,
                outcome: side.outcome,
                bye: side.bye,
                games: side.games,
            };
            tally.count(self.numbers[side.player], &result, scoring);
        }
        tally
    }
}

/// One entrant's side of a table whose result counts.
pub(crate) struct Side {
    /// The opponent; none for a bye or an opponent no longer known.
    pub(crate) opponent: Option<usize>,
    /// Whether the entrant won (greater), drew (equal), or lost (less); a bye is won.
    pub(crate) outcome: Ordering,
    pub(crate) bye: bool,
    /// The games the entrant won, lost, and drew; none for a bye.
    pub(crate) games: (u32, u32, u32),
}

/// Where an event stands, by entrant.
#[derive(Clone)]
pub(crate) struct Tally {
    pub(crate) points: Vec<u32>,
    pub(crate) wins: Vec<u32>,
    pub(crate) losses: Vec<u32>,
    pub(crate) draws: Vec<u32>,
    pub(crate) byes: Vec<bool>,
    /// Whether the entrant won each of their rounds, in order, a bye among the wins.
    won: Vec<Vec<bool>>,
    /// The matches counted as played, and the points they earned: byes among them where
    /// the scoring says a bye is played.
    played: Vec<u32>,
    played_points: Vec<u32>,
    played_losses: Vec<u32>,
    game_points: Vec<u32>,
    games: Vec<u32>,
    /// Each opponent, once for each match against them.
    pub(crate) opponents: Vec<Vec<usize>>,
}

impl Tally {
    pub(crate) fn new(entrants: usize) -> Self {
        Self {
            points: vec![0; entrants],
            wins: vec![0; entrants],
            losses: vec![0; entrants],
            draws: vec![0; entrants],
            byes: vec![false; entrants],
            won: vec![Vec::new(); entrants],
            played: vec![0; entrants],
            played_points: vec![0; entrants],
            played_losses: vec![0; entrants],
            game_points: vec![0; entrants],
            games: vec![0; entrants],
            opponents: vec![Vec::new(); entrants],
        }
    }

    /// Count one entrant's side of a table.
    pub(crate) fn count(&mut self, entrant: usize, side: &Side, scoring: &Scoring) {
        let points = match side.outcome {
            _ if side.bye => scoring.bye,
            Ordering::Greater => scoring.win,
            Ordering::Equal => scoring.draw,
            Ordering::Less => 0,
        };
        self.points[entrant] += points;
        let count = match side.outcome {
            Ordering::Greater => &mut self.wins[entrant],
            Ordering::Equal => &mut self.draws[entrant],
            Ordering::Less => &mut self.losses[entrant],
        };
        *count += 1;
        self.byes[entrant] |= side.bye;
        self.won[entrant].push(side.outcome == Ordering::Greater);
        if !side.bye || scoring.bye_is_played {
            let (won, lost, drawn) = if side.bye {
                (BYE_GAMES, 0, 0)
            } else {
                side.games
            };
            self.played[entrant] += 1;
            self.played_points[entrant] += points;
            self.played_losses[entrant] += u32::from(side.outcome == Ordering::Less);
            self.game_points[entrant] += GAME_WIN * won + drawn;
            self.games[entrant] += won + lost + drawn;
        }
        self.opponents[entrant].extend(side.opponent);
    }

    /// The rounds the event has completed: the most any entrant has played.
    fn rounds(&self) -> usize {
        self.won.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Each entrant's values of the scoring's tiebreakers, in its order. The random step
    /// draws from the seed given, or reads 0 for everyone when none is.
    pub(crate) fn tiebreakers(
        &self,
        scoring: &Scoring,
        entrants: usize,
        seed: Option<(u32, &[String])>,
    ) -> Vec<Vec<f64>> {
        let measures = Measures::new(self, scoring);
        (0..entrants)
            .map(|entrant| {
                (scoring.tiebreakers.iter())
                    .map(|rule| match (rule.tiebreaker, seed) {
                        (Tiebreaker::Random, Some((seed, ids))) => drawn(seed, &ids[entrant]),
                        (Tiebreaker::Random, None) => 0.0,
                        (tiebreaker, _) => measures.tiebreaker(entrant, tiebreaker, rule.floor),
                    })
                    .map(|value| (value * PLACES).round() / PLACES)
                    .collect()
            })
            .collect()
    }

    /// Each entrant's place in the scoring's order, as a key that sorts greater for a
    /// better place: points, then each tiebreaker read so that greater is better.
    pub(crate) fn keys(
        &self,
        scoring: &Scoring,
        entrants: usize,
        seed: Option<(u32, &[String])>,
    ) -> Vec<Vec<i64>> {
        let values = self.tiebreakers(scoring, entrants, seed);
        values
            .into_iter()
            .enumerate()
            .map(|(entrant, values)| {
                let mut key = vec![i64::from(self.points[entrant])];
                key.extend(scoring.tiebreakers.iter().zip(values).map(|(rule, value)| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        reason = "a tiebreaker is a share of one, so nine places of it fit in 64 bits"
                    )]
                    let read = (value * PLACES).round() as i64;
                    if rule.tiebreaker.higher_is_better() {
                        read
                    } else {
                        -read
                    }
                }));
                key
            })
            .collect()
    }
}

/// The entrants, best first by their keys, and by number, which is the order of their ids,
/// among the level.
pub(crate) fn order(keys: &[Vec<i64>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|one, other| keys[*other].cmp(&keys[*one]).then(one.cmp(other)));
    order
}

/// The shares and weighed wins of every entrant, which the tiebreakers read.
struct Measures<'t> {
    tally: &'t Tally,
    match_win: Vec<f64>,
    game_win: Vec<f64>,
    match_loss: Vec<f64>,
    cumulative: Vec<f64>,
}

impl<'t> Measures<'t> {
    fn new(tally: &'t Tally, scoring: &Scoring) -> Self {
        let share = |part: u32, whole: u64| {
            if whole == 0 {
                0.0
            } else {
                (f64::from(part) / whole as f64).min(1.0)
            }
        };
        let entrants = 0..tally.points.len();
        let possible = |entrant: usize| u64::from(scoring.win) * u64::from(tally.played[entrant]);
        let rounds = tally.rounds();
        Self {
            tally,
            match_win: (entrants.clone())
                .map(|entrant| share(tally.played_points[entrant], possible(entrant)))
                .collect(),
            game_win: (entrants.clone())
                .map(|entrant| {
                    let games = u64::from(GAME_WIN) * u64::from(tally.games[entrant]);
                    share(tally.game_points[entrant], games)
                })
                .collect(),
            match_loss: (entrants.clone())
                .map(|entrant| {
                    let played = u64::from(tally.played[entrant]);
                    share(tally.played_losses[entrant], played)
                })
                .collect(),
            cumulative: entrants
                .map(|entrant| cumulative(&tally.won[entrant], rounds))
                .collect(),
        }
    }

    fn tiebreaker(&self, entrant: usize, tiebreaker: Tiebreaker, floor: f64) -> f64 {
        let opponents = |measure: &dyn Fn(usize) -> f64| self.mean(entrant, floor, measure);
        let own = |measure: &[f64], entrant: usize| measure[entrant].max(floor);
        match tiebreaker {
            Tiebreaker::GameWin => own(&self.game_win, entrant),
            Tiebreaker::OpponentsMatchWin => opponents(&|other| own(&self.match_win, other)),
            Tiebreaker::OpponentsGameWin => opponents(&|other| own(&self.game_win, other)),
            Tiebreaker::OpponentsOpponentsMatchWin => {
                opponents(&|other| self.tiebreaker(other, Tiebreaker::OpponentsMatchWin, floor))
            }
            Tiebreaker::CumulativeMatchPoints => own(&self.cumulative, entrant),
            Tiebreaker::MatchLoss => own(&self.match_loss, entrant),
            Tiebreaker::OpponentsMatchLoss => opponents(&|other| own(&self.match_loss, other)),
            Tiebreaker::OpponentsCumulativeMatchPoints => {
                opponents(&|other| own(&self.cumulative, other))
            }
            Tiebreaker::Random => 0.0,
        }
    }

    /// The mean of a measure over an entrant's opponents, one for each match against them;
    /// the floor for an entrant who has met no one.
    fn mean(&self, entrant: usize, floor: f64, measure: &dyn Fn(usize) -> f64) -> f64 {
        let opponents = &self.tally.opponents[entrant];
        if opponents.is_empty() {
            floor
        } else {
            let total: f64 = opponents.iter().map(|other| measure(*other)).sum();
            total / opponents.len() as f64
        }
    }
}

/// Cumulative match points: over rounds 1 to R, the sum of 2^R − 2^(r−1) for each round r
/// won, over that sum for every round. Each weight is divided by 2^R first, as
/// 1 − 2^(r−1−R), so that no number grows with R; their sum is R − 1 + 2^−R. A round an
/// entrant has no table in, after they left, is not won.
fn cumulative(won: &[bool], rounds: usize) -> f64 {
    if rounds == 0 {
        return 0.0;
    }
    let weight =
        |round: usize| 1.0 - 0.5_f64.powi(i32::try_from(rounds - round).unwrap_or(i32::MAX));
    let total: f64 = (0..rounds).map(weight).sum();
    let wins: f64 = (won.iter().enumerate())
        .filter(|(_, won)| **won)
        .map(|(round, _)| weight(round))
        .sum();
    wins / total
}

/// A player's number drawn from a seed, from 0 up to 1: SplitMix64's output function over
/// the seed and the FNV-1a hash of the player's id, so it depends on nothing else.
fn drawn(seed: u32, player: &str) -> f64 {
    let hash = player
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    let mixed = crate::mix(hash ^ (u64::from(seed) << 32 | u64::from(seed)));
    (mixed >> 11) as f64 / (1_u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cumulative_match_points_weigh_an_early_win_more() {
        // Three rounds weigh 7, 6, and 4 of 17.
        let close = |won: &[bool], expected: f64| {
            assert!((cumulative(won, 3) - expected).abs() < 1e-12, "{won:?}");
        };
        close(&[true, false, true], 11.0 / 17.0);
        close(&[true, false, false], 7.0 / 17.0);
        close(&[false, false, true], 4.0 / 17.0);
        close(&[true, true, true], 1.0);
        close(&[true], 7.0 / 17.0);
        assert!((cumulative(&[false, false, false, true], 4) - 8.0 / 49.0).abs() < 1e-12);
        assert_eq!(cumulative(&[], 0), 0.0);
    }

    #[test]
    fn a_drawn_number_depends_only_on_the_seed_and_the_player() {
        assert_eq!(drawn(7, "a"), drawn(7, "a"));
        assert_ne!(drawn(7, "a"), drawn(8, "a"));
        assert_ne!(drawn(7, "a"), drawn(7, "b"));
        assert!((0.0..1.0).contains(&drawn(7, "a")));
    }
}
