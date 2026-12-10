//! The one way an estimate is stated: with its sample, its interval, and its method.
//!
//! This is the platform's convention, computed the same way. A proportion's interval is
//! the Wilson score interval. Any other statistic's is a percentile bootstrap of 2,000
//! replicates over the games, which are the independent unit. A sample of nothing gives an
//! unknown estimate, never zero.
//!
//! Each bootstrap replicate has a stream of its own, from the run's seed and the
//! replicate's number, so an interval does not depend on how many threads computed it.

use riffle_engine::rng::{Stream, Use};
use serde::Serialize;

use crate::tally::in_parallel;

pub const LEVEL: f64 = riffle_core_math::LEVEL;
pub const REPLICATES: u64 = 2000;
pub const WILSON: &str = "wilson";
pub const BOOTSTRAP: &str = "percentile-bootstrap";
pub const METHOD_VERSION: &str = "1";
pub const UNIT: &str = "games";

/// A statistic with what it takes to read it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Estimate {
    /// `None` when unknown: a sample of nothing estimates nothing.
    pub value: Option<f64>,
    pub n: u64,
    pub interval_low: Option<f64>,
    pub interval_high: Option<f64>,
    pub method: &'static str,
}

/// A proportion from successes out of n, with its Wilson score interval, as the core
/// computes it. More successes than games is not a count, and estimates nothing.
pub fn wilson(successes: u64, n: u64) -> Estimate {
    let share = riffle_core_math::wilson(successes, n);
    Estimate {
        value: share.value,
        n,
        interval_low: share.interval_low,
        interval_high: share.interval_high,
        method: WILSON,
    }
}

/// The mean of whole-number values, with its percentile bootstrap interval.
///
/// `counts[value]` is the number of games with that value. Each replicate draws as many
/// games as there are, with replacement, and takes their mean; the interval is the middle
/// 95 % of the replicates. `first_stream` keeps the streams of one estimate apart from
/// those of the next.
pub fn bootstrap_mean(counts: &[u64], seed: u64, first_stream: u64, threads: usize) -> Estimate {
    let n: u64 = counts.iter().sum();
    let total: u64 = counts
        .iter()
        .zip(0u64..)
        .map(|(count, value)| count * value)
        .sum();
    let unknown = Estimate {
        value: None,
        n,
        interval_low: None,
        interval_high: None,
        method: BOOTSTRAP,
    };
    if n == 0 {
        return unknown;
    }
    let mean = |sum: u64| sum as f64 / n as f64;
    let value = Some(mean(total));
    let draws = u32::try_from(n).expect("a run has fewer games than a stream's bound");
    // A game drawn by its number among all games has the value whose running count
    // first passes that number.
    let mut running = Vec::with_capacity(counts.len());
    counts.iter().fold(0, |before, count| {
        running.push(before + count);
        before + count
    });
    if n == 1 || counts.iter().filter(|count| **count > 0).count() == 1 {
        // One game has no spread to resample, and games all alike resample to themselves.
        let same = if n == 1 { None } else { value };
        return Estimate {
            value,
            interval_low: same,
            interval_high: same,
            ..unknown
        };
    }
    let replicate = |index: u64| -> u64 {
        let mut stream = Stream::new(seed, Use::Replicates, first_stream + index);
        let drawn = (0..draws).map(|_| {
            let game = u64::from(stream.below(draws));
            running.partition_point(|upto| *upto <= game) as u64
        });
        drawn.sum()
    };
    let mut sums = in_parallel(REPLICATES, threads, |range| {
        range.map(replicate).collect::<Vec<u64>>()
    })
    .concat();
    sums.sort_unstable();
    let tail = (1.0 - LEVEL) / 2.0;
    let quantile = |q: f64| {
        // On the line between the two nearest replicates.
        let at = q * (sums.len() - 1) as f64;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the place is between zero and the last replicate's, and its whole part is wanted"
        )]
        let below = at as usize;
        let above = (below + 1).min(sums.len() - 1);
        mean(sums[below]) + (mean(sums[above]) - mean(sums[below])) * (at - below as f64)
    };
    Estimate {
        value,
        interval_low: Some(quantile(tail)),
        interval_high: Some(quantile(1.0 - tail)),
        ..unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_of_nothing_or_more_successes_than_games_is_unknown() {
        assert_eq!(wilson(0, 0).value, None);
        assert_eq!(wilson(3, 2).value, None);
        assert_eq!(bootstrap_mean(&[0, 0, 0], 1, 0, 1).value, None);
    }

    #[test]
    fn a_bootstrap_interval_holds_the_mean_and_does_not_depend_on_threads() {
        // 300 games at turn 3, 500 at turn 4, 200 at turn 5: the mean is 3.9.
        let counts = [0, 0, 0, 300, 500, 200];
        let one = bootstrap_mean(&counts, 20_261_202, 0, 1);
        assert_eq!(one.value, Some(3.9));
        assert_eq!(one.n, 1000);
        let (low, high) = (one.interval_low.unwrap(), one.interval_high.unwrap());
        // The standard error of the mean is 0.7 / sqrt(1000) = 0.022, so the interval is
        // about 3.9 - 0.043 to 3.9 + 0.043.
        assert!(
            (3.84..3.87).contains(&low) && (3.93..3.96).contains(&high),
            "{low} to {high}"
        );
        assert_eq!(one, bootstrap_mean(&counts, 20_261_202, 0, 7));
        assert_ne!(one, bootstrap_mean(&counts, 20_261_202, REPLICATES, 1));
    }

    #[test]
    fn games_all_alike_have_an_interval_of_one_point() {
        let estimate = bootstrap_mean(&[0, 0, 0, 40], 5, 0, 2);
        assert_eq!(
            (
                estimate.value,
                estimate.interval_low,
                estimate.interval_high
            ),
            (Some(3.0), Some(3.0), Some(3.0))
        );
        assert_eq!(bootstrap_mean(&[0, 1], 5, 0, 2).interval_low, None);
    }
}
