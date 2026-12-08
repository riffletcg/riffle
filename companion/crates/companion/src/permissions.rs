//! What each client's publisher allows a program like this one to do.
//!
//! The answers are facts about publishers' terms, kept in one file that is built into the
//! program: a person cannot switch on what a publisher has not allowed. Whatever the file
//! does not say is forbidden, so a client it does not list is not read at all, and a
//! client listed without a line for the live overlay gets no overlay.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clients::Client;

const BUILT_IN: &str = include_str!("../permissions.json");

/// What may be shown over a client while a game or a draft is under way.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Live {
    pub allowed: bool,
    /// The events in which nothing may be shown, each by the start of its name in the
    /// client's log.
    pub forbidden_events: Vec<String>,
    /// Whether a guess at the rest of the opponent's deck, from the cards they have shown,
    /// may be shown during a game. Some publishers forbid it outright, as Riot does for
    /// Legends of Runeterra.
    pub opponent_guess: bool,
}

/// One client's permissions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Allowed {
    /// The log may be read on the person's own computer.
    pub read_log: bool,
    /// Finished games may be sent to Riffle when the person has chosen to share them.
    pub upload: bool,
    pub live: Live,
}

/// Every client's permissions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    #[serde(default)]
    clients: BTreeMap<Client, Allowed>,
}

impl Permissions {
    /// The permissions built into the program.
    pub fn built_in() -> Self {
        serde_json::from_str(BUILT_IN).expect("the permissions built into the program are read")
    }

    /// Permissions from JSON in the built-in file's form.
    pub fn read(json: &str) -> serde_json::Result<Self> {
        serde_json::from_str(json)
    }

    /// What a client's publisher allows, which is nothing for a client the file leaves out.
    pub fn of(&self, client: Client) -> Allowed {
        self.clients.get(&client).cloned().unwrap_or_default()
    }
}

impl Live {
    /// Whether an event is one in which nothing may be shown.
    pub fn forbids(&self, event: &str) -> bool {
        self.forbidden_events
            .iter()
            .any(|forbidden| event.starts_with(forbidden.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_permissions_allow_reading_arenas_log_and_nothing_live() {
        let arena = Permissions::built_in().of(Client::Arena);
        assert!(arena.read_log);
        assert!(!arena.live.allowed && !arena.live.opponent_guess);
        assert!(!arena.upload);
    }

    #[test]
    fn whatever_the_file_does_not_say_is_forbidden() {
        let nothing = Permissions::read("{}").expect("an empty file is read");
        assert_eq!(nothing.of(Client::Arena), Allowed::default());
        assert!(!Allowed::default().read_log);

        let some = Permissions::read(r#"{"clients": {"arena": {"read_log": true}}}"#);
        let arena = some
            .expect("a file with one line is read")
            .of(Client::Arena);
        assert!(arena.read_log && !arena.upload && !arena.live.allowed);
    }

    #[test]
    fn a_misspelt_permission_is_refused_rather_than_ignored() {
        assert!(Permissions::read(r#"{"clients": {"arena": {"live_overlay": true}}}"#).is_err());
    }

    #[test]
    fn an_event_is_forbidden_by_the_start_of_its_name() {
        let live = Live {
            allowed: true,
            forbidden_events: vec!["Qualifier".to_owned()],
            opponent_guess: false,
        };
        assert!(live.forbids("Qualifier_Weekend_20260101"));
        assert!(!live.forbids("Traditional_Ladder"));
    }
}
