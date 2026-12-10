//! Whole numbers moved between integer types: a count kept as `usize` crosses as `u32`, and
//! Postgres, which has no unsigned types, keeps signed what the wire gives as unsigned. Each
//! move is held at the nearest bound instead of wrapping.

/// An integer type's least and greatest values.
pub trait Bounded {
    /// The least value.
    const LEAST: Self;
    /// The greatest value.
    const MOST: Self;
}

macro_rules! bounded {
    ($($integer:ty),*) => {
        $(impl Bounded for $integer {
            const LEAST: Self = <$integer>::MIN;
            const MOST: Self = <$integer>::MAX;
        })*
    };
}

bounded!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

/// A whole number in another integer type, held at that type's nearest bound where it does
/// not fit: a negative number becomes an unsigned type's zero, and one too large its greatest.
pub fn saturate<T, U>(number: T) -> U
where
    T: Copy + Default + PartialOrd,
    U: TryFrom<T> + Bounded,
{
    U::try_from(number).unwrap_or(if number < T::default() {
        U::LEAST
    } else {
        U::MOST
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_fits_is_kept_and_one_that_does_not_is_held_at_the_nearest_bound() {
        assert_eq!(saturate::<i64, u64>(7), 7);
        assert_eq!(saturate::<i64, u64>(-1), 0);
        assert_eq!(saturate::<u64, i64>(u64::MAX), i64::MAX);
        assert_eq!(saturate::<i64, i32>(i64::MIN), i32::MIN);
        assert_eq!(saturate::<usize, u32>(usize::MAX), u32::MAX);
        assert_eq!(saturate::<usize, i64>(3), 3);
    }
}
