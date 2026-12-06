//! Feature flags, evaluated in the service.
//!
//! Unfinished work is merged switched off behind a flag and switched on by configuration.
//! A flag is removed once its feature is fully on; [`overdue`] names the flags that have
//! stayed longer than they should, for a test to fail on.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use time::{Date, Duration};

/// One flag: its name, and the day it was added.
#[derive(Debug, PartialEq)]
pub struct Flag {
    pub name: &'static str,
    pub since: Date,
}

/// The flags that are on.
#[derive(Clone, Debug, Default)]
pub struct Flags {
    on: BTreeSet<String>,
}

impl Flags {
    /// The flags named are on and every other is off.
    pub fn on<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            on: names.into_iter().map(str::to_owned).collect(),
        }
    }

    pub fn is_on(&self, flag: &Flag) -> bool {
        self.on.contains(flag.name)
    }
}

/// The flags older than the age a flag may reach.
pub fn overdue<'a>(flags: &[&'a Flag], today: Date, oldest: Duration) -> Vec<&'a Flag> {
    flags
        .iter()
        .copied()
        .filter(|flag| today - flag.since > oldest)
        .collect()
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const COMMENTS: Flag = Flag {
        name: "social.comments",
        since: date!(2026 - 12 - 02),
    };

    #[test]
    fn a_flag_is_off_until_it_is_named() {
        assert!(!Flags::default().is_on(&COMMENTS));
        assert!(Flags::on(["social.comments"]).is_on(&COMMENTS));
    }

    #[test]
    fn a_flag_kept_too_long_is_named_as_overdue() {
        let limit = Duration::days(180);
        assert!(overdue(&[&COMMENTS], date!(2027 - 03 - 01), limit).is_empty());
        assert_eq!(
            overdue(&[&COMMENTS], date!(2027 - 07 - 01), limit),
            [&COMMENTS]
        );
    }
}
