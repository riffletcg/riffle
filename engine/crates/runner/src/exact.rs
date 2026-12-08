//! The check of simulated estimates against exact values.
//!
//! Where a statistic has a closed form, the core's exact value is set beside the estimate.
//! A 95 % interval should miss the true value about one time in twenty, so a few misses
//! among many estimates are expected and many are not. The check counts the misses and
//! fails when there are more than chance allows: more than the number that independent
//! intervals, each missing one time in twenty, would exceed one time in a thousand. The
//! estimates of one run share their games, so they are not independent, and the bound is
//! a convention, stated here, not a proof. An exact value of 0 or 1 is not a matter of
//! chance: the estimate must equal it.

use serde::Serialize;

use crate::results::Row;
use crate::statistics::LEVEL;

/// How often the check may fail a correct simulation, if its intervals were independent.
pub const FALSE_ALARM: f64 = 0.001;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Checks {
    pub level: f64,
    /// The estimates compared with an exact value that is neither 0 nor 1.
    pub checked: u64,
    /// How many of them have the exact value outside their interval.
    pub outside: u64,
    /// The most that may be outside for the check to pass.
    pub allowed: u64,
    /// The estimates whose exact value is 0 or 1.
    pub certain: u64,
    /// How many of them differ from it.
    pub certain_wrong: u64,
    pub passed: bool,
}

/// The fewest misses that independent trials, each missing with the chance given, stay at
/// or under with a chance of at least `1 - FALSE_ALARM`.
fn allowed(trials: u64, miss: f64) -> u64 {
    // The chance of each number of misses, from none upward, summed until enough.
    let mut chance = (0..trials).fold(1.0, |chance, _| chance * (1.0 - miss));
    let mut summed = chance;
    let mut misses = 0;
    while summed < 1.0 - FALSE_ALARM && misses < trials {
        chance *= (trials - misses) as f64 / (misses + 1) as f64 * miss / (1.0 - miss);
        summed += chance;
        misses += 1;
    }
    misses
}

/// Mark each row that has an exact value as within its interval or not, and judge the run.
pub fn check(rows: &mut [Row]) -> Checks {
    let (mut checked, mut outside, mut certain, mut certain_wrong) = (0, 0, 0, 0);
    for row in rows.iter_mut() {
        let (Some(exact), Some(numerator), Some(value)) =
            (row.exact_value, &row.exact_numerator, row.value)
        else {
            continue;
        };
        let sure = numerator == "0" || Some(numerator) == row.exact_denominator.as_ref();
        #[allow(
            clippy::float_cmp,
            reason = "a certain value is worked out exactly, so it must be met exactly"
        )]
        let within = if sure {
            value == exact
        } else {
            row.interval_low.is_some_and(|low| low <= exact)
                && row.interval_high.is_some_and(|high| exact <= high)
        };
        row.within = Some(within);
        let (count, wrong) = if sure {
            (&mut certain, &mut certain_wrong)
        } else {
            (&mut checked, &mut outside)
        };
        *count += 1;
        *wrong += u64::from(!within);
    }
    let allowed = allowed(checked, 1.0 - LEVEL);
    Checks {
        level: LEVEL,
        checked,
        outside,
        allowed,
        certain,
        certain_wrong,
        passed: outside <= allowed && certain_wrong == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_allowance_is_the_binomial_quantile() {
        // With no trials nothing may miss. Of 20 intervals that each miss one time in
        // twenty, 5 or fewer miss with a chance of 0.99967 and 4 or fewer with 0.99743.
        assert_eq!(allowed(0, 0.05), 0);
        assert_eq!(allowed(1, 0.05), 1);
        assert_eq!(allowed(20, 0.05), 5);
        assert_eq!(allowed(100, 0.05), 13);
    }
}
