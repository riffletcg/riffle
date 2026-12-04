//! Exact fractions, and their nearest doubles by integer arithmetic alone, so every build
//! gives the same bits.

use num_bigint::BigUint;
use num_integer::Integer;
use num_traits::{One, ToPrimitive, Zero};
use riffle_core_api::Exact;

/// A fraction of whole numbers in lowest terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fraction {
    numerator: BigUint,
    denominator: BigUint,
}

impl Fraction {
    /// `numerator / denominator`, reduced. The denominator must not be zero.
    pub fn new(numerator: BigUint, denominator: BigUint) -> Self {
        let shared = numerator.gcd(&denominator);
        Self {
            numerator: numerator / &shared,
            denominator: denominator / shared,
        }
    }

    pub fn one() -> Self {
        Self::new(BigUint::one(), BigUint::one())
    }

    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }

    pub fn times(&self, other: &Self) -> Self {
        Self::new(
            &self.numerator * &other.numerator,
            &self.denominator * &other.denominator,
        )
    }

    /// `self / other`; `other` must not be zero.
    pub fn over(&self, other: &Self) -> Self {
        Self::new(
            &self.numerator * &other.denominator,
            &self.denominator * &other.numerator,
        )
    }

    /// One minus a fraction that is at most one.
    pub fn complement(&self) -> Self {
        Self::new(
            &self.denominator - &self.numerator,
            self.denominator.clone(),
        )
    }

    pub fn exact(&self) -> Exact {
        Exact {
            numerator: self.numerator.to_string(),
            denominator: self.denominator.to_string(),
            value: self.nearest_double(),
        }
    }

    /// The double nearest the fraction, ties to even.
    ///
    /// The quotient is taken to 64 or 65 bits with the remainder kept as a sticky bit, so
    /// the one rounding the conversion to a double makes is the correct one. A value too
    /// small for a normal double may be rounded twice.
    fn nearest_double(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        let bits = |number: &BigUint| i64::try_from(number.bits()).unwrap_or(i64::MAX);
        let shift = (64 + bits(&self.denominator) - bits(&self.numerator)).max(0);
        let (mut quotient, remainder) = (&self.numerator << shift).div_rem(&self.denominator);
        let mut exponent = -shift;
        let mut sticky = !remainder.is_zero();
        while quotient.bits() > 64 {
            sticky |= quotient.bit(0);
            quotient >>= 1;
            exponent += 1;
        }
        let top = quotient.to_u64().unwrap_or(u64::MAX) | u64::from(sticky);
        scale(top as f64, exponent)
    }
}

/// `value` times two to the `exponent`, by exact multiplications.
fn scale(mut value: f64, mut exponent: i64) -> f64 {
    while exponent != 0 {
        let step = exponent.clamp(-1000, 1000);
        // A double whose bits hold only an exponent is that power of two.
        let biased = u64::try_from(1023 + step).unwrap_or(0);
        value *= f64::from_bits(biased << 52);
        exponent -= step;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fraction(numerator: u64, denominator: u64) -> Fraction {
        Fraction::new(numerator.into(), denominator.into())
    }

    #[test]
    fn a_fraction_is_kept_in_lowest_terms() {
        assert_eq!(fraction(6, 8), fraction(3, 4));
        assert_eq!(fraction(6, 8).exact().numerator, "3");
        assert_eq!(fraction(6, 8).exact().denominator, "4");
    }

    #[test]
    fn the_nearest_double_is_the_one_division_gives_for_small_fractions() {
        for (numerator, denominator) in [(1, 3), (2, 3), (1, 10), (7, 1), (22, 7), (1, 1), (0, 5)] {
            let expected = numerator as f64 / denominator as f64;
            assert_eq!(fraction(numerator, denominator).nearest_double(), expected);
        }
    }

    #[test]
    fn the_nearest_double_rounds_a_tie_to_even_and_anything_above_it_up() {
        // 2^53 + 1 lies exactly between two doubles; the even one is 2^53.
        let tie = (1u64 << 53) + 1;
        assert_eq!(fraction(tie, 1).nearest_double(), 9_007_199_254_740_992.0);
        // One part in 2^11 above the tie is nearer the double above.
        let above = Fraction::new(BigUint::from(tie) * 2048u32 + 1u32, 2048u32.into());
        assert_eq!(above.nearest_double(), 9_007_199_254_740_994.0);
    }

    #[test]
    fn the_nearest_double_of_a_huge_fraction_is_right() {
        let big = Fraction::new(
            BigUint::from(10u32).pow(400) * 3u32,
            BigUint::from(10u32).pow(400) * 4u32 + 1u32,
        );
        assert_eq!(big.nearest_double(), 0.75);
        let tiny = Fraction::new(BigUint::one(), BigUint::from(2u32).pow(1000));
        assert_eq!(tiny.nearest_double(), f64::from_bits((1023 - 1000) << 52));
    }

    #[test]
    fn arithmetic_gives_the_fractions_worked_by_hand() {
        assert_eq!(fraction(1, 2).times(&fraction(2, 3)), fraction(1, 3));
        assert_eq!(fraction(1, 2).over(&fraction(3, 4)), fraction(2, 3));
        assert_eq!(fraction(1, 4).complement(), fraction(3, 4));
    }
}
