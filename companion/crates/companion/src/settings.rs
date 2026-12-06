//! What the person chose: where a client's log is when it is not in the usual place, what
//! is shared, and whether overlays are hidden.
//!
//! The settings are one JSON file a person can also edit by hand. A missing file is the
//! defaults, under which nothing is shared. A file that cannot be read is a failure, never
//! quietly the defaults: the person's choice not to share must not be lost to a typing
//! mistake.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::clients::Client;
use crate::{Error, Result};

/// What is sent to Riffle, each kind of data on its own switch, all off until turned on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sharing {
    /// Each finished match, as the reader gives it: no raw log, and nothing that names an
    /// account, a player, or a computer.
    pub matches: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// A client's log, where the person named a path for it. A client without one is read
    /// at the usual place for the system.
    pub logs: BTreeMap<Client, PathBuf>,
    pub sharing: Sharing,
    /// Hide every overlay, whatever a client allows.
    pub tournament_mode: bool,
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(Error::file(path, error)),
        };
        serde_json::from_str(&text).map_err(|error| Error::file(path, error))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).expect("settings are plain data");
        fs::write(path, text + "\n").map_err(|error| Error::file(path, error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_file_nothing_is_shared_and_no_path_is_named() {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let settings = Settings::load(&folder.path().join("settings.json")).expect("defaults");
        assert_eq!(settings, Settings::default());
        assert!(!settings.sharing.matches && !settings.tournament_mode);
        assert!(settings.logs.is_empty());
    }

    #[test]
    fn settings_come_back_as_they_were_saved() {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let path = folder.path().join("settings.json");
        let mut settings = Settings::default();
        settings
            .logs
            .insert(Client::Arena, "/somewhere/Player.log".into());
        settings.tournament_mode = true;
        settings.save(&path).expect("the settings are saved");
        assert_eq!(
            Settings::load(&path).expect("the settings are read"),
            settings
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_is_a_failure_and_not_the_defaults() {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let path = folder.path().join("settings.json");
        for broken in ["{", r#"{"sharing": {"matchs": true}}"#] {
            fs::write(&path, broken).expect("the file is written");
            assert!(Settings::load(&path).is_err(), "{broken} was read");
        }
    }
}
