//! Money held exactly, as whole millionths, and the days money moves on. The readers and
//! writers of amounts and currency codes are public, so every crate that reads money reads it
//! by the same rules.

use std::fmt;

/// The places an amount of money is kept to: the design's `decimal(18,6)`.
pub const PLACES: usize = 6;
/// The places a rate between currencies is kept to: `decimal(18,8)`.
pub(crate) const RATE_PLACES: usize = 8;
/// The most whole digits an amount or a rate may have.
const WHOLE_DIGITS: usize = 12;

/// A decimal written as text, as a whole number of its smallest place: `-12.5` to six
/// places is `-12_500_000`. The text is an optional minus sign, whole digits with no
/// leading zero, and optionally a point and up to `places` digits; nothing else is read.
pub fn decimal(text: &str, places: usize) -> Option<i128> {
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let whole_read =
        digits(whole) && whole.len() <= WHOLE_DIGITS && (whole == "0" || !whole.starts_with('0'));
    let fraction_read =
        fraction.is_none_or(|fraction| digits(fraction) && fraction.len() <= places);
    if !(whole_read && fraction_read) {
        return None;
    }
    let fraction = fraction.unwrap_or_default();
    let padded = format!("{whole}{fraction:0<places$}");
    let value: i128 = padded.parse().ok()?;
    Some(if negative { -value } else { value })
}

/// An amount of whole millionths written as the shortest decimal that is it: `12.5`, `-3`,
/// `0.000001`.
pub fn written(millionths: i128) -> String {
    #[allow(clippy::cast_possible_truncation, reason = "the places are six")]
    let scale = 10_i128.pow(PLACES as u32);
    let sign = if millionths < 0 { "-" } else { "" };
    let (whole, fraction) = (millionths.abs() / scale, millionths.abs() % scale);
    if fraction == 0 {
        return format!("{sign}{whole}");
    }
    let fraction = format!("{fraction:0>PLACES$}");
    format!("{sign}{whole}.{}", fraction.trim_end_matches('0'))
}

/// Whether text is a currency's code: two to twelve capital letters, digits, or
/// underscores, starting with a letter, such as `USD` or `TIX`.
pub fn currency(text: &str) -> bool {
    let bytes = text.as_bytes();
    (2..=12).contains(&bytes.len())
        && bytes[0].is_ascii_uppercase()
        && (bytes.iter())
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_')
}

/// The part of a total that `part` of `whole` copies carry, to the nearest millionth, a
/// half going to the even one.
///
/// Splitting a total by taking each part's share of what is left, over the copies left,
/// gives parts that sum to the total exactly, whatever the order.
pub(crate) fn share(total: i128, part: i64, whole: i64) -> i128 {
    let (scaled, whole) = (total * i128::from(part), i128::from(whole));
    let (quotient, remainder) = (scaled.div_euclid(whole), scaled.rem_euclid(whole));
    match (2 * remainder).cmp(&whole) {
        std::cmp::Ordering::Less => quotient,
        std::cmp::Ordering::Greater => quotient + 1,
        std::cmp::Ordering::Equal => quotient + quotient.rem_euclid(2),
    }
}

/// A day of the proleptic Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Day {
    pub year: i32,
    month: u32,
    day: u32,
}

fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Day {
    /// A day written `YYYY-MM-DD`.
    pub fn read(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && (bytes.iter().enumerate())
                .all(|(at, byte)| at == 4 || at == 7 || byte.is_ascii_digit());
        if !shaped {
            return None;
        }
        let (year, month, day) = (
            text[..4].parse().ok()?,
            text[5..7].parse().ok()?,
            text[8..].parse().ok()?,
        );
        let real = (1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day);
        real.then_some(Self { year, month, day })
    }

    /// The same day a year later; a year after 29 February is 28 February.
    pub fn a_year_later(self) -> Self {
        let year = self.year + 1;
        Self {
            year,
            month: self.month,
            day: self.day.min(days_in(year, self.month)),
        }
    }
}

impl fmt::Display for Day {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decimal_is_read_exactly_to_its_places() {
        assert_eq!(decimal("12.5", PLACES), Some(12_500_000));
        assert_eq!(decimal("-0.000001", PLACES), Some(-1));
        assert_eq!(decimal("0.001", PLACES), Some(1_000));
        assert_eq!(
            decimal("999999999999.999999", PLACES),
            Some(999_999_999_999_999_999)
        );
        assert_eq!(decimal("1.23456789", RATE_PLACES), Some(123_456_789));
        for unread in [
            "",
            "-",
            "1.",
            ".5",
            "01",
            "1.0000001",
            "1e3",
            "+1",
            " 1",
            "1,5",
            "1000000000000",
        ] {
            assert_eq!(decimal(unread, PLACES), None, "{unread:?}");
        }
    }

    #[test]
    fn an_amount_is_written_as_its_shortest_decimal() {
        assert_eq!(written(12_500_000), "12.5");
        assert_eq!(written(-3_000_000), "-3");
        assert_eq!(written(1), "0.000001");
        assert_eq!(written(0), "0");
        assert_eq!(written(-1_000), "-0.001");
    }

    #[test]
    fn shares_round_half_to_even_and_sum_to_the_total() {
        assert_eq!(share(10_000_000, 1, 3), 3_333_333);
        assert_eq!(share(5, 1, 2), 2);
        assert_eq!(share(7, 1, 2), 4);
        assert_eq!(share(-5, 1, 2), -2);
        let (mut left, mut copies, mut parts) = (10_000_000_i128, 7_i64, Vec::new());
        for part in [2, 1, 3, 1] {
            let taken = share(left, part, copies);
            parts.push(taken);
            (left, copies) = (left - taken, copies - part);
        }
        assert_eq!(parts.iter().sum::<i128>(), 10_000_000);
        assert_eq!(left, 0);
    }

    #[test]
    fn a_currency_code_is_capitals_digits_and_underscores() {
        assert!(currency("USD") && currency("TIX") && currency("PLAY_POINTS"));
        assert!(!currency("usd") && !currency("U") && !currency("1AB") && !currency("US D"));
    }

    #[test]
    fn days_are_real_days_and_a_year_after_a_leap_day_is_the_last_of_february() {
        assert_eq!(
            Day::read("2024-02-29")
                .map(|day| day.to_string())
                .as_deref(),
            Some("2024-02-29")
        );
        assert_eq!(Day::read("2023-02-29"), None);
        assert_eq!(Day::read("2024-13-01"), None);
        assert_eq!(Day::read("2026-12-01T19:02"), None);
        let leap_day = Day::read("2024-02-29").unwrap();
        assert_eq!(leap_day.a_year_later(), Day::read("2025-02-28").unwrap());
    }
}
