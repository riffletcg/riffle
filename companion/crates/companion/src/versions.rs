//! How the reader stands with each version of each client.
//!
//! A client changes its log when it updates, and a reader written for one version may
//! misread the next. Each version the reader has been checked against, on sample logs of
//! that version kept as fixtures, is listed in one file built into the program with how the
//! reader did: working, degraded, or broken. A version the file does not list is
//! unverified. The window says how the version it reads stands, and while it is
//! unverified the companion holds on to the logs it wrote, so that they can be downloaded
//! and read again once the reader is updated.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clients::Client;

const BUILT_IN: &str = include_str!("../versions.json");

/// How the reader stands with one version of a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// Its sample logs are read whole.
    Working,
    /// Its sample logs are read, but some of what they hold is missed.
    Degraded,
    /// Its sample logs are misread or not read at all.
    Broken,
    /// It has not been checked.
    Unverified,
}

/// Every client's checked versions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Versions {
    #[serde(default)]
    clients: BTreeMap<Client, BTreeMap<String, Standing>>,
}

impl Versions {
    /// The versions built into the program.
    pub fn built_in() -> Self {
        serde_json::from_str(BUILT_IN).expect("the versions built into the program are read")
    }

    /// Versions from JSON in the built-in file's form.
    pub fn read(json: &str) -> serde_json::Result<Self> {
        serde_json::from_str(json)
    }

    /// How the reader stands with a version of a client, which is unverified for a version
    /// the file does not list.
    pub fn of(&self, client: Client, version: &str) -> Standing {
        let listed = self
            .clients
            .get(&client)
            .and_then(|listed| listed.get(version));
        listed.copied().unwrap_or(Standing::Unverified)
    }

    /// Every version listed, with its client and standing.
    pub fn listed(&self) -> impl Iterator<Item = (Client, &str, Standing)> {
        self.clients.iter().flat_map(|(client, versions)| {
            versions
                .iter()
                .map(move |(version, standing)| (*client, version.as_str(), *standing))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_the_file_does_not_list_is_unverified() {
        let versions = Versions::read(
            r#"{"clients": {"arena": {"2026.1.0.1": "working", "2026.2.0.0": "degraded"}}}"#,
        )
        .expect("the file is read");
        assert_eq!(versions.of(Client::Arena, "2026.1.0.1"), Standing::Working);
        assert_eq!(versions.of(Client::Arena, "2026.2.0.0"), Standing::Degraded);
        assert_eq!(
            versions.of(Client::Arena, "2026.3.0.0"),
            Standing::Unverified
        );
        assert_eq!(versions.listed().count(), 2);
        assert_eq!(
            Versions::default().of(Client::Arena, "2026.1.0.1"),
            Standing::Unverified
        );
    }

    #[test]
    fn a_misspelt_standing_is_refused_rather_than_ignored() {
        assert!(Versions::read(r#"{"clients": {"arena": {"1": "fine"}}}"#).is_err());
        assert!(Versions::read(r#"{"client": {}}"#).is_err());
    }

    #[test]
    fn the_built_in_file_is_read() {
        let _ = Versions::built_in();
    }
}
