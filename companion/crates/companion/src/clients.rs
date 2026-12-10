//! The game clients the companion reads, and where each writes its log.

use std::path::{Path, PathBuf};

use riffle_core_api::GameLog;
use riffle_core_imports::mtg::arena;
use serde::{Deserialize, Serialize};

use crate::catalog::Rarity;

/// A game client whose log the companion can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Client {
    /// Magic: The Gathering Arena.
    Arena,
}

impl Client {
    pub const ALL: [Self; 1] = [Self::Arena];

    /// The client's name in settings, in the permissions file, and in every kept row.
    pub fn code(self) -> &'static str {
        match self {
            Self::Arena => "arena",
        }
    }

    /// Read the client's log with the core's reader for it.
    pub fn read(self, log: &[u8]) -> GameLog {
        match self {
            Self::Arena => arena::parse(log),
        }
    }

    /// Whether the client crafts cards by rarity.
    pub fn crafts(self) -> bool {
        self.wildcard(Rarity::Common).is_some()
    }

    /// The counter in the client's inventory that holds what crafts a card of a rarity,
    /// where the client crafts cards that way.
    pub fn wildcard(self, rarity: Rarity) -> Option<&'static str> {
        match (self, rarity) {
            (Self::Arena, Rarity::Basic) => None,
            (Self::Arena, Rarity::Common) => Some("WildCardCommons"),
            (Self::Arena, Rarity::Uncommon) => Some("WildCardUnCommons"),
            (Self::Arena, Rarity::Rare) => Some("WildCardRares"),
            (Self::Arena, Rarity::Mythic) => Some("WildCardMythics"),
        }
    }
}

/// An operating system, as far as it decides where a client keeps its log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    Windows,
    MacOs,
    Linux,
}

impl System {
    /// The system this program was built for, when it is one a client runs on.
    pub fn current() -> Option<Self> {
        match std::env::consts::OS {
            "windows" => Some(Self::Windows),
            "macos" => Some(Self::MacOs),
            "linux" => Some(Self::Linux),
            _ => None,
        }
    }
}

/// Where a client writes its log on a system, under the person's home folder.
///
/// These are the places the clients themselves use. Arena has no build for Linux: there it
/// runs under Steam's Proton, the Steam Deck included, and writes inside the folder Steam
/// keeps for the game, whose number in Steam is 2141910. A person who runs the client some
/// other way names the path in the settings; the companion never searches for a log.
pub fn default_log(client: Client, system: System, home: &Path) -> PathBuf {
    let Client::Arena = client;
    let folders: &[&str] = match system {
        System::Windows => &["AppData", "LocalLow"],
        System::MacOs => &["Library", "Logs"],
        System::Linux => &[
            ".local",
            "share",
            "Steam",
            "steamapps",
            "compatdata",
            "2141910",
            "pfx",
            "drive_c",
            "users",
            "steamuser",
            "AppData",
            "LocalLow",
        ],
    };
    let log = ["Wizards Of The Coast", "MTGA", "Player.log"];
    let parts = folders.iter().chain(&log);
    parts.fold(home.to_owned(), |path, part| path.join(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_has_the_place_arena_writes_its_log() {
        let home = Path::new("home");
        let place = |system| default_log(Client::Arena, system, home);
        assert_eq!(
            place(System::MacOs),
            Path::new("home/Library/Logs/Wizards Of The Coast/MTGA/Player.log")
        );
        assert_eq!(
            place(System::Windows),
            Path::new("home/AppData/LocalLow/Wizards Of The Coast/MTGA/Player.log")
        );
        assert!(
            place(System::Linux)
                .starts_with("home/.local/share/Steam/steamapps/compatdata/2141910")
        );
        assert!(place(System::Linux).ends_with("LocalLow/Wizards Of The Coast/MTGA/Player.log"));
    }
}
