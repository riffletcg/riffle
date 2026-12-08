//! The times the saved cards are written with, and the ids made from them.

use riffle_core_api::{Code, Moment, Problem};
use riffle_core_store::Result;
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, UtcOffset};
use uuid::Builder;

/// SHA-256 over a domain and parts, each ended by a line feed, so that the same parts always
/// give the same bytes and no two lists of parts run together.
pub(crate) fn digest(domain: &str, parts: &[&str]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in std::iter::once(&domain).chain(parts) {
        hash.update(part);
        hash.update("\n");
    }
    hash.finalize().into()
}

/// A moment a change happens at, checked and written as the database keeps a time.
pub(crate) struct Time {
    milliseconds: u64,
    /// RFC 3339 to the millisecond, with the offset the moment was read in:
    /// `2026-12-01T19:02:11.250-05:00`, or `Z` for no offset.
    pub(crate) text: String,
}

impl Time {
    /// Check a moment and write it. A moment before 1970, past the year 9999, or with an
    /// offset that is not whole minutes under a day is refused.
    pub(crate) fn new(at: &Moment) -> Result<Self> {
        let invalid = || {
            let params = [
                ("milliseconds", at.milliseconds.into()),
                ("utc_offset", i64::from(at.utc_offset).into()),
            ];
            Problem::new(Code::ScanTimeInvalid, "", &params)
        };
        let milliseconds = u64::try_from(at.milliseconds).map_err(|_| invalid())?;
        let offset = UtcOffset::from_whole_seconds(at.utc_offset)
            .ok()
            .filter(|offset| offset.seconds_past_minute() == 0 && offset.whole_hours().abs() < 24)
            .ok_or_else(invalid)?;
        let local =
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(at.milliseconds) * 1_000_000)
                .ok()
                .and_then(|instant| instant.checked_to_offset(offset))
                .ok_or_else(invalid)?;
        let zone = if offset.is_utc() {
            "Z".to_owned()
        } else {
            let sign = if offset.is_negative() { '-' } else { '+' };
            let (hours, minutes, _) = offset.as_hms();
            format!("{sign}{:02}:{:02}", hours.abs(), minutes.abs())
        };
        let text = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}{zone}",
            local.year(),
            u8::from(local.month()),
            local.day(),
            local.hour(),
            local.minute(),
            local.second(),
            local.millisecond(),
        );
        Ok(Self { milliseconds, text })
    }

    /// The day of the moment in the place it was read in, `YYYY-MM-DD`.
    pub(crate) fn day(&self) -> String {
        self.text[..10].to_owned()
    }

    /// A new version 7 UUID (RFC 9562) for this moment: its milliseconds, then random bits,
    /// so ids made later sort later.
    pub(crate) fn new_id(&self) -> Result<String> {
        let mut random = [0; 10];
        getrandom::fill(&mut random)
            .map_err(|_| Problem::new(Code::CryptoNoRandomness, "", &[]))?;
        let id = Builder::from_unix_timestamp_millis(self.milliseconds, &random).into_uuid();
        Ok(id.to_string())
    }

    /// A version 7 UUID (RFC 9562) for the moment whose other bits are drawn from the parts:
    /// the same change made at the same moment is the same row, and the ids sort by time, as
    /// those [`Time::new_id`] makes do.
    pub(crate) fn derived_id(&self, parts: &[&str]) -> String {
        let mut bits = [0; 10];
        bits.copy_from_slice(&digest("riffle-change", parts)[..10]);
        Builder::from_unix_timestamp_millis(self.milliseconds, &bits)
            .into_uuid()
            .to_string()
    }
}

/// A time as the exported files write it: to the second, with its offset. A time kept to
/// the millisecond loses its fraction; any other text is given back as it is.
pub(crate) fn to_the_second(exact: &str) -> String {
    match exact.split_at_checked(19) {
        Some((seconds, rest)) if rest.starts_with('.') => {
            let zone = rest[1..].trim_start_matches(|c: char| c.is_ascii_digit());
            format!("{seconds}{zone}")
        }
        _ => exact.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(milliseconds: i64, utc_offset: i32) -> Result<String> {
        Time::new(&Moment {
            milliseconds,
            utc_offset,
        })
        .map(|time| time.text)
    }

    #[test]
    fn a_moment_is_written_to_the_millisecond_with_its_offset() {
        assert_eq!(
            written(1_796_169_731_250, -18_000).unwrap(),
            "2026-12-01T19:02:11.250-05:00"
        );
        assert_eq!(
            written(1_798_761_600_007, 49_500).unwrap(),
            "2027-01-01T13:45:00.007+13:45"
        );
        assert_eq!(
            written(1_798_761_599_000, 0).unwrap(),
            "2026-12-31T23:59:59.000Z"
        );
        assert_eq!(
            written(0, -12_600).unwrap(),
            "1969-12-31T20:30:00.000-03:30"
        );
    }

    #[test]
    fn a_moment_that_cannot_be_written_is_refused() {
        for (milliseconds, utc_offset) in [(-1, 0), (0, 30), (0, 86_400), (i64::MAX, 0)] {
            let problem = written(milliseconds, utc_offset).unwrap_err();
            assert_eq!(problem.code, "scan.time_invalid");
        }
    }

    #[test]
    fn an_id_is_a_version_7_uuid_that_carries_its_milliseconds() {
        let time = Time::new(&Moment {
            milliseconds: 1_796_169_731_250,
            utc_offset: 0,
        })
        .unwrap();
        let id = uuid::Uuid::parse_str(&time.new_id().unwrap()).unwrap();
        assert_eq!(id.get_version_num(), 7);
        let (seconds, nanos) = id.get_timestamp().unwrap().to_unix();
        assert_eq!(
            seconds * 1000 + u64::from(nanos / 1_000_000),
            1_796_169_731_250
        );
        assert_ne!(time.new_id().unwrap(), time.new_id().unwrap());
    }

    #[test]
    fn the_files_write_a_time_to_the_second() {
        assert_eq!(
            to_the_second("2026-12-01T19:02:11.250-05:00"),
            "2026-12-01T19:02:11-05:00"
        );
        assert_eq!(
            to_the_second("2026-12-31T23:59:59.000Z"),
            "2026-12-31T23:59:59Z"
        );
        assert_eq!(
            to_the_second("2026-12-01T19:02:11-05:00"),
            "2026-12-01T19:02:11-05:00"
        );
    }
}
