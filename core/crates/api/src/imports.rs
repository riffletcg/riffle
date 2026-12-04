//! What crosses for a game client's log: the person's own games, with nothing that names an
//! account, a player, or a computer.
//!
//! A card is the client's own number for it. A time is in milliseconds since the start of
//! 1970 in UTC.

use crate::{Problem, Stamp};

record! {
    /// A count of one card.
    pub struct CardCount {
        pub card: u32,
        pub count: u32,
    }
}

record! {
    /// A deck as it was submitted to an event or to a game.
    pub struct LoggedDeck {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub event: Option<String>,
        pub main: Vec<CardCount>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub sideboard: Vec<CardCount>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub command: Vec<CardCount>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub companions: Vec<CardCount>,
    }
}

record! {
    /// One game of a match, from the seat of the person whose log it is.
    ///
    /// `opponent_cards` are the cards the opponent showed, each once.
    pub struct LoggedGame {
        pub number: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub on_the_play: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub won: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub turns: Option<u32>,
        pub mulligans: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub deck: Option<LoggedDeck>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub opponent_cards: Vec<u32>,
    }
}

record! {
    /// One match and its games.
    pub struct LoggedMatch {
        pub match_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub event: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub started_at: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub won: Option<bool>,
        pub games: Vec<LoggedGame>,
    }
}

record! {
    /// One pick of a draft: the cards shown and the cards taken.
    pub struct LoggedPick {
        pub pack: u32,
        pub pick: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub shown: Vec<u32>,
        pub picked: Vec<u32>,
    }
}

record! {
    /// One draft's picks, in order. Packs and picks count from one.
    pub struct LoggedDraft {
        pub event: String,
        pub picks: Vec<LoggedPick>,
    }
}

record! {
    /// A reading of a ladder's rank.
    pub struct RankReading {
        pub ladder: String,
        #[serde(rename = "class", default, skip_serializing_if = "Option::is_none")]
        pub rank_class: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub level: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub step: Option<u32>,
    }
}

record! {
    /// One of a client's counters, such as gems, a wildcard count, or the vault's progress.
    pub struct Counter {
        pub counter: String,
        pub value: i64,
    }
}

record! {
    /// A reading of what the person holds in the client: the counters, and the cards where
    /// the client still writes them.
    pub struct LoggedInventory {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub counters: Vec<Counter>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub cards: Vec<CardCount>,
    }
}

record! {
    /// A client's log read into the person's own games.
    ///
    /// `lines` is how many lines the log had. `unknown` is how many entries the parser did
    /// not know or could not read; they are counted and never stop the reading.
    pub struct GameLog {
        pub stamp: Stamp,
        pub client: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub client_version: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub matches: Vec<LoggedMatch>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub decks: Vec<LoggedDeck>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub drafts: Vec<LoggedDraft>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub ranks: Vec<RankReading>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub inventories: Vec<LoggedInventory>,
        pub lines: u32,
        pub unknown: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
