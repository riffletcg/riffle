//! What the person chose: where a client's log is when it is not in the usual place, what
//! is shared, and whether overlays are hidden.
//!
//! The settings are one JSON file a person can also edit by hand. A missing file is the
//! defaults, under which nothing is shared. A file that cannot be read is a failure, never
//! quietly the defaults: the person's choice not to share must not be lost to a typing
//! mistake.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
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

    /// Save the settings whole or not at all: they are written to a file beside the old
    /// one, which then takes its place, so a crash part way leaves the old file as it was.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).expect("settings are plain data") + "\n";
        let mut beside = path.as_os_str().to_owned();
        beside.push(".new");
        let beside = PathBuf::from(beside);
        let write = || {
            let mut file = File::create(&beside)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::rename(&beside, path)
        };
        write().map_err(|error| {
            let _ = fs::remove_file(&beside);
            Error::file(path, error)
        })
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
    fn saving_replaces_the_file_whole_and_leaves_nothing_beside_it() {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let path = folder.path().join("settings.json");
        // What a crash part way through an earlier save would have left.
        fs::write(folder.path().join("settings.json.new"), "{").expect("a stray file");
        fs::write(&path, r#"{"tournament_mode": false}"#).expect("the old settings");
        let settings = Settings {
            tournament_mode: true,
            ..Settings::default()
        };
        settings.save(&path).expect("the settings are saved");
        assert_eq!(Settings::load(&path).expect("they are read"), settings);
        let files: Vec<_> = fs::read_dir(folder.path())
            .expect("the folder is listed")
            .map(|file| file.expect("a file").file_name())
            .collect();
        assert_eq!(files, ["settings.json"]);
    }

    #[test]
    fn a_save_that_fails_leaves_the_old_file_as_it_was() {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let path = folder.path().join("settings.json");
        fs::write(&path, "{}\n").expect("the old settings");
        // A folder where the new file would go makes the write fail before the old file
        // is touched.
        fs::create_dir(folder.path().join("settings.json.new")).expect("a folder in the way");
        let settings = Settings {
            tournament_mode: true,
            ..Settings::default()
        };
        assert!(settings.save(&path).is_err());
        assert_eq!(fs::read_to_string(&path).expect("the old file"), "{}\n");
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
