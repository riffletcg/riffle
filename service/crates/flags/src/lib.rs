//! Feature flags, evaluated in the service.
//!
//! Unfinished work is merged switched off behind a flag and switched on by configuration.
//! A flag is removed once its feature is fully on; [`overdue`] names the flags that have
//! stayed longer than they should, for a test to fail on. A flag more than one area asks,
//! such as [`PUBLIC_CONTENT`], is defined here, below them all.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use axum::http::StatusCode;
use riffle_service_kernel::Problem;
use time::macros::date;
use time::{Date, Duration};

/// The age past which a flag fails the audit (ADR 0044): long enough to finish a feature and
/// switch it fully on, and short enough that no flag becomes permanent.
pub const OLDEST: Duration = Duration::days(180);

/// What people show each other beyond a secret link: lists and items of their own making
/// shared with a group or with anyone, the profiles and the search that find them, editing a
/// list together, suggestions, and stream overlays. They put users' words and pictures in
/// front of other people, so they stay off until the content policy and a named copyright
/// agent are in place (ADR 0030).
pub const PUBLIC_CONTENT: Flag = Flag {
    name: "lists.public_content",
    since: date!(2026 - 12 - 02),
};

/// The refusal of public content while [`PUBLIC_CONTENT`] is off.
pub const PUBLIC_CONTENT_OFF: &str = "lists.public_content_off";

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

    /// Refuse a request for what a flag holds back while the flag is off, as if nothing were
    /// there, with the refusal's code and words.
    pub fn require(&self, flag: &Flag, code: &str, title: &str) -> Result<(), Problem> {
        if self.is_on(flag) {
            Ok(())
        } else {
            Err(Problem::new(StatusCode::NOT_FOUND, code, title))
        }
    }

    /// Refuse a request for public content while [`PUBLIC_CONTENT`] is off.
    pub fn public_content_on(&self) -> Result<(), Problem> {
        self.require(
            &PUBLIC_CONTENT,
            PUBLIC_CONTENT_OFF,
            "Content people show each other is not open yet.",
        )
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
    fn what_a_flag_holds_back_is_not_found_while_it_is_off() {
        let refused = Flags::default().public_content_on().unwrap_err();
        assert_eq!(
            (refused.status, refused.code.as_str()),
            (404, PUBLIC_CONTENT_OFF)
        );
        assert!(Flags::on([PUBLIC_CONTENT.name]).public_content_on().is_ok());
    }

    #[test]
    fn a_flag_kept_too_long_is_named_as_overdue() {
        let limit = OLDEST;
        assert!(overdue(&[&COMMENTS], date!(2027 - 03 - 01), limit).is_empty());
        assert_eq!(
            overdue(&[&COMMENTS], date!(2027 - 07 - 01), limit),
            [&COMMENTS]
        );
    }
}
