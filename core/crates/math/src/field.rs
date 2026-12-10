//! The match win rate an archetype can expect against a field, with a percentile bootstrap
//! interval.
//!
//! Each matchup's decided matches are resampled with replacement, keeping their number, so
//! the field's weights are applied to every replicate alike. The random numbers come from
//! Mulberry32 started at a fixed seed, and every step is an exactly rounded operation done
//! in one order, so a host gives the same bits for the same matches on every machine. The
//! method is the website's own, moved here: a site and an app give one interval.

use std::collections::BTreeMap;

use riffle_core_api::{Bootstrap, Code, ExpectedWinRate, FieldShare, Matchup, Problem, Stamp};

use crate::LEVEL;

/// How many times the matches are resampled; the convention asks for at least 2,000.
pub const REPLICATES: usize = 2_000;
/// Where the random numbers start, so the same matches always give the same interval.
pub const SEED: u32 = 20_261_207;
/// The most decided matches an estimate resamples, which bounds the time resampling takes.
pub const MAX_MATCHES: u64 = 100_000;

/// How the bootstrap resamples, published so that a host says so without a copy of its own.
pub fn bootstrap() -> Bootstrap {
    Bootstrap {
        stamp: Stamp::new(None),
        #[allow(
            clippy::cast_possible_truncation,
            reason = "the replicates are two thousand"
        )]
        replicates: REPLICATES as u32,
        seed: SEED,
    }
}

/// The replicates' places of the interval's ends: the 2.5th and 97.5th percentiles.
const LOW: usize = REPLICATES * 25 / 1_000;
const HIGH: usize = (REPLICATES * 975).div_ceil(1_000) - 1;

/// Random numbers from 0 up to 1: Mulberry32, a small, fast generator of 32 bits.
struct Mulberry32(u32);

impl Mulberry32 {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut mixed = (self.0 ^ (self.0 >> 15)).wrapping_mul(self.0 | 1);
        mixed ^= mixed.wrapping_add((mixed ^ (mixed >> 7)).wrapping_mul(mixed | 61));
        f64::from(mixed ^ (mixed >> 14)) / 4_294_967_296.0
    }
}

/// An opponent met: its name, its decided matches, the matches won, and the matches won in
/// each replicate.
#[derive(Clone, Debug, PartialEq)]
struct Met {
    opponent: String,
    n: u64,
    won: u64,
    replicates: Vec<u32>,
}

impl Met {
    fn rate(&self, won: u64) -> f64 {
        won as f64 / self.n as f64
    }
}

/// An archetype's decided matches against each opponent, resampled once, so that the win rate
/// it can expect is weighed against any number of fields without resampling them again.
///
/// The resampling depends on the matches alone, never on a field, so each field is given the
/// same bits [`expected_win_rate`] gives it. A page whose reader moves the field's weights
/// keeps one for each archetype and weighs it again: the matches are drawn `REPLICATES` times
/// once, rather than each time a weight moves.
#[derive(Clone, Debug, PartialEq)]
pub struct ResampledMatchups {
    archetype: String,
    /// Each opponent met, in the order of their names.
    met: Vec<Met>,
    /// Why the matches were not resampled: there were more than `MAX_MATCHES`.
    problems: Vec<Problem>,
}

impl ResampledMatchups {
    /// Resample an archetype's decided matches against each opponent, in the order of the
    /// opponents' names, with its own matches against itself left out. Matchups that name
    /// one opponent twice are added together. More than `MAX_MATCHES` matches are not
    /// resampled, and every field weighed against them is answered with the problem.
    pub fn new(archetype: &str, matchups: &[Matchup]) -> Self {
        let mut resampled = Self {
            archetype: archetype.to_owned(),
            met: Vec::new(),
            problems: Vec::new(),
        };
        let matches: u64 = matchups
            .iter()
            .filter(|matchup| matchup.opponent != archetype)
            .map(|matchup| u64::from(matchup.wins) + u64::from(matchup.losses))
            .sum();
        if matches > MAX_MATCHES {
            let params = [
                ("name", "matches".into()),
                ("value", matches.into()),
                ("maximum", MAX_MATCHES.into()),
            ];
            resampled
                .problems
                .push(Problem::new(Code::MathTooLarge, "/matchups", &params));
            return resampled;
        }

        let mut decided: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        for matchup in matchups {
            let (wins, losses) = decided.entry(matchup.opponent.as_str()).or_default();
            *wins += u64::from(matchup.wins);
            *losses += u64::from(matchup.losses);
        }
        let mut random = Mulberry32(SEED);
        resampled.met = decided
            .into_iter()
            .filter(|(opponent, (wins, losses))| *opponent != archetype && wins + losses > 0)
            .map(|(opponent, (wins, losses))| {
                let n = wins + losses;
                let rate = wins as f64 / n as f64;
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "at most `MAX_MATCHES` matches, so a count of wins fits in 32 bits"
                )]
                let replicates = (0..REPLICATES)
                    .map(|_| (0..n).filter(|_| random.next() < rate).count() as u32)
                    .collect();
                Met {
                    opponent: opponent.to_owned(),
                    n,
                    won: wins,
                    replicates,
                }
            })
            .collect();
        resampled
    }

    /// The match win rate the archetype can expect against a field, with a 95 % percentile
    /// bootstrap interval: what [`expected_win_rate`] gives for the same matches and field.
    pub fn expected_win_rate(&self, field: &[FieldShare]) -> ExpectedWinRate {
        let mut expected = ExpectedWinRate {
            stamp: Stamp::new(None),
            n: 0,
            value: None,
            interval_low: None,
            interval_high: None,
            covered: 0.0,
            level: LEVEL,
            method: "percentile_bootstrap".to_owned(),
            method_version: "1".to_owned(),
            problems: self.problems.clone(),
        };
        if !expected.problems.is_empty() {
            return expected;
        }

        let mut weights: BTreeMap<&str, f64> = BTreeMap::new();
        for share in field {
            let weight = if share.weight > 0.0 {
                share.weight
            } else {
                0.0
            };
            *weights.entry(share.archetype.as_str()).or_default() += weight;
        }
        let total: f64 = weights.values().sum();
        let mirror = weights.get(self.archetype.as_str()).copied().unwrap_or(0.0);
        let met: Vec<(f64, &Met)> = (self.met.iter())
            .filter_map(|met| {
                let weight = weights.get(met.opponent.as_str()).copied().unwrap_or(0.0);
                (weight > 0.0).then_some((weight, met))
            })
            .collect();
        let weight = met.iter().fold(mirror, |sum, (weight, _)| sum + weight);
        if weight > 0.0 {
            let weigh = |rate: &dyn Fn(&Met) -> f64| {
                met.iter()
                    .fold(mirror / 2.0, |sum, (weight, met)| sum + weight * rate(met))
                    / weight
            };
            let mut spread: Vec<f64> = (0..REPLICATES)
                .map(|at| weigh(&|met| met.rate(u64::from(met.replicates[at]))))
                .collect();
            spread.sort_by(f64::total_cmp);
            expected.n = met.iter().map(|(_, met)| met.n).sum();
            expected.value = Some(weigh(&|met| met.rate(met.won)));
            expected.interval_low = Some(spread[LOW]);
            expected.interval_high = Some(spread[HIGH]);
            expected.covered = weight / total;
        }
        expected
    }
}

/// The match win rate an archetype can expect against a field, from its decided matches
/// against each opponent, with a 95 % percentile bootstrap interval.
///
/// Each matchup's win rate is weighed by its opponent's weight in the field, and the mirror,
/// the archetype against itself, counts one half. Opponents never met are left out and the
/// rest of the field weighed again, so `covered` says how much of the field the rate rests
/// on. Matchups and shares that name one archetype twice are added together, and a weight
/// that is not a number above zero counts as none. To weigh the same matches against many
/// fields, resample them once with [`ResampledMatchups`].
pub fn expected_win_rate(
    archetype: &str,
    matchups: &[Matchup],
    field: &[FieldShare],
) -> ExpectedWinRate {
    ResampledMatchups::new(archetype, matchups).expected_win_rate(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interval_s_ends_are_the_2_5th_and_97_5th_percentiles() {
        assert_eq!((LOW, HIGH), (50, 1_949));
    }

    fn matchup(opponent: &str, wins: u32, losses: u32) -> Matchup {
        Matchup {
            opponent: opponent.to_owned(),
            wins,
            losses,
        }
    }

    fn share(archetype: &str, weight: f64) -> FieldShare {
        FieldShare {
            archetype: archetype.to_owned(),
            weight,
        }
    }

    #[test]
    fn a_field_gives_the_website_s_numbers_for_its_matches() {
        let matchups = [
            matchup("Elves", 7, 3),
            matchup("Control", 7, 1),
            matchup("Burn", 2, 0),
        ];
        let field = [
            share("Burn", 5.0),
            share("Elves", 4.0),
            share("Control", 3.0),
        ];
        let expected = expected_win_rate("Burn", &matchups, &field);
        assert_eq!(
            (
                expected.value,
                expected.interval_low,
                expected.interval_high
            ),
            (
                Some(0.660_416_666_666_666_7),
                Some(0.558_333_333_333_333_3),
                Some(0.758_333_333_333_333_3)
            )
        );
        assert_eq!((expected.n, expected.covered), (18, 1.0));
    }

    #[test]
    fn matches_resampled_once_give_each_field_what_a_call_of_its_own_gives() {
        let matchups = [
            matchup("Elves", 7, 3),
            matchup("Control", 70, 41),
            matchup("Burn", 2, 0),
            matchup("Elves", 1, 4),
            matchup("Merfolk", 0, 0),
        ];
        let fields = [
            vec![
                share("Burn", 5.0),
                share("Elves", 4.0),
                share("Control", 3.0),
            ],
            vec![share("Control", 1.0), share("Merfolk", 3.0)],
            vec![
                share("Elves", 2.0),
                share("Elves", 1.0),
                share("Tron", -1.0),
            ],
            vec![share("Burn", 1.0)],
            vec![],
        ];
        let resampled = ResampledMatchups::new("Burn", &matchups);
        for field in &fields {
            let one = resampled.expected_win_rate(field);
            assert_eq!(one, expected_win_rate("Burn", &matchups, field));
            assert_eq!(one, resampled.expected_win_rate(field));
        }
    }

    #[test]
    fn too_many_matches_are_not_resampled_and_every_field_says_so() {
        let resampled = ResampledMatchups::new("Burn", &[matchup("Elves", 60_000, 40_001)]);
        for field in [vec![share("Elves", 1.0)], vec![share("Burn", 1.0)]] {
            let expected = resampled.expected_win_rate(&field);
            assert_eq!(expected.problems[0].code, Code::MathTooLarge.as_str());
            assert_eq!((expected.value, expected.covered), (None, 0.0));
        }
    }

    #[test]
    fn mulberry32_gives_the_website_s_numbers_from_its_seed() {
        // The first three numbers the website's generator gives from the seed.
        let mut random = Mulberry32(SEED);
        let first: Vec<f64> = (0..3).map(|_| random.next()).collect();
        assert_eq!(
            first,
            [
                0.138_699_824_456_125_5,
                0.837_337_104_836_478_8,
                0.849_921_970_395_371_3
            ]
        );
    }
}
