//! The Wilson score interval for a proportion.
//!
//! It keeps its coverage for small samples and for shares near 0 or 1, where the textbook
//! interval does not (Brown, Cai, and DasGupta, "Interval Estimation for a Binomial
//! Proportion", Statistical Science 16(2), 2001). It gives the same bits as the platform's
//! analyses, which compute it in Python.

/// The 0.975 quantile of the standard normal distribution, for a 95 % interval: to the last
/// bit, the value the platform takes from Python's `statistics.NormalDist`.
const Z: f64 = 1.959_963_984_540_053_4;

/// The share and the bounds of its interval, for a sample of `n` above zero with no more
/// than `n` successes.
pub(crate) fn wilson(successes: u64, n: u64) -> (f64, f64, f64) {
    let count = n as f64;
    let share = successes as f64 / count;
    let scale = 1.0 + Z * Z / count;
    let centre = (share + Z * Z / (2.0 * count)) / scale;
    // 4n² is formed as a whole number first, as Python forms it, so that both round alike.
    let squared = (4 * u128::from(n) * u128::from(n)) as f64;
    let half = Z * (share * (1.0 - share) / count + Z * Z / squared).sqrt() / scale;
    // The bounds at the ends are exact, and rounding must not push them past 0 or 1.
    let low = if successes == 0 { 0.0 } else { centre - half };
    let high = if successes == n { 1.0 } else { centre + half };
    (share, low, high)
}
