//! A share's interval: what any 95 % interval for a proportion must do. The values to the
//! last bit are the contract's vectors.

use proptest::prelude::*;
use riffle_core_math::{LEVEL, wilson};

#[test]
fn three_of_ten_is_a_share_of_three_tenths_with_an_interval_around_it() {
    let share = wilson(3, 10);
    assert_eq!(share.value, Some(0.3));
    let (low, high) = (share.interval_low.unwrap(), share.interval_high.unwrap());
    // Worked by hand: the centre is (0.3 + z²/20) / (1 + z²/10) and the half width
    // z √(0.021 + z²/400) / (1 + z²/10), with z the 0.975 quantile, 1.959964.
    assert!((low - 0.107_791).abs() < 1e-6, "{low}");
    assert!((high - 0.603_222).abs() < 1e-6, "{high}");
    assert_eq!((share.level, share.method.as_str()), (LEVEL, "wilson"));
}

#[test]
fn a_sample_of_nothing_has_no_share_and_no_interval() {
    let share = wilson(0, 0);
    assert_eq!(
        (share.value, share.interval_low, share.interval_high),
        (None, None, None)
    );
    assert!(share.problems.is_empty());
}

#[test]
fn more_successes_than_tries_is_a_problem_with_no_share() {
    let share = wilson(11, 10);
    assert_eq!(share.value, None);
    assert_eq!(share.problems[0].code, "math.out_of_range");
    assert_eq!(share.problems[0].path, "/successes");
}

/// A part of `n` tries, rounded down.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the part is between nought and one, so the result is between none and the tries"
)]
fn part_of(n: u64, part: f64) -> u64 {
    (n as f64 * part) as u64
}

proptest! {
    #[test]
    fn the_interval_holds_the_share_within_nought_and_one(n in 1u64..=1_000_000, part in 0.0..=1.0f64) {
        let successes = part_of(n, part);
        let share = wilson(successes, n);
        let (value, low, high) = (share.value.unwrap(), share.interval_low.unwrap(), share.interval_high.unwrap());
        prop_assert!(0.0 <= low && low <= value && value <= high && high <= 1.0);
    }

    #[test]
    fn failures_have_the_interval_of_successes_turned_over(n in 1u64..=100_000, part in 0.0..=1.0f64) {
        let successes = part_of(n, part);
        let (won, lost) = (wilson(successes, n), wilson(n - successes, n));
        prop_assert!((won.interval_low.unwrap() - (1.0 - lost.interval_high.unwrap())).abs() < 1e-12);
        prop_assert!((won.interval_high.unwrap() - (1.0 - lost.interval_low.unwrap())).abs() < 1e-12);
    }

    #[test]
    fn more_of_the_same_share_narrows_the_interval(successes in 0u64..=50, more in 2u64..=20) {
        let n = 50;
        let width = |share: riffle_core_api::Proportion| share.interval_high.unwrap() - share.interval_low.unwrap();
        prop_assert!(width(wilson(successes * more, n * more)) < width(wilson(successes, n)));
    }
}
