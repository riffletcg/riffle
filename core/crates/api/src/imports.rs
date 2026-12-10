//! What crosses for a game client's log: the person's own games, with nothing that names an
//! account, a player, or a computer.
//!
//! A card is the client's own number for it. A time is in milliseconds since the start of
//! 1970 in UTC.

use crate::{Problem, Stamp};

record! {
    /// A count of one card.
    pub struct CardCount {
        /// The client's own number for the card.
        pub card: u32,
        /// How many copies.
        pub count: u32,
    }
}

record! {
    /// A deck as it was submitted to an event or to a game.
    pub struct LoggedDeck {
        /// The event the deck was submitted to; absent when the log names none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub event: Option<String>,
        /// The main deck's cards.
        pub main: Vec<CardCount>,
        /// The sideboard's cards; empty when it has none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub sideboard: Vec<CardCount>,
        /// The command zone's cards; empty when it has none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub command: Vec<CardCount>,
        /// The companions; empty when the deck has none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub companions: Vec<CardCount>,
    }
}

record! {
    /// One game of a match, from the seat of the person whose log it is.
    ///
    /// `opponent_cards` are the cards the opponent showed, each once.
    pub struct LoggedGame {
        /// The game's number in the match, counted from one.
        pub number: u32,
        /// Whether the person played first; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub on_the_play: Option<bool>,
        /// Whether the person won the game; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub won: Option<bool>,
        /// How many turns the game lasted; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub turns: Option<u32>,
        /// How many mulligans the person took.
        pub mulligans: u32,
        /// The deck the person submitted for the game; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub deck: Option<LoggedDeck>,
        /// The cards the opponent showed, each once; empty when none was seen.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub opponent_cards: Vec<u32>,
    }
}

record! {
    /// One match and its games.
    pub struct LoggedMatch {
        /// The client's id for the match.
        pub match_id: String,
        /// The event the match was played in; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub event: Option<String>,
        /// When the match began, in milliseconds since the start of 1970 in UTC; absent when the
        /// log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub started_at: Option<i64>,
        /// Whether the person won the match; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub won: Option<bool>,
        /// The match's games, by number.
        pub games: Vec<LoggedGame>,
    }
}

record! {
    /// One pick of a draft: the cards shown and the cards taken.
    pub struct LoggedPick {
        /// The pack's number, counted from one.
        pub pack: u32,
        /// The pick's number in the pack, counted from one.
        pub pick: u32,
        /// The cards shown; empty when the log does not say.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub shown: Vec<u32>,
        /// The cards taken.
        pub picked: Vec<u32>,
    }
}

record! {
    /// One draft's picks, in order. Packs and picks count from one.
    pub struct LoggedDraft {
        /// The draft's event.
        pub event: String,
        /// The draft's picks, in order.
        pub picks: Vec<LoggedPick>,
    }
}

record! {
    /// A reading of a ladder's rank.
    pub struct RankReading {
        /// The ladder, such as `constructed` or `limited`.
        pub ladder: String,
        /// The rank's class, by the client's name for it, written `class` in JSON; absent when the
        /// log does not say.
        #[serde(rename = "class", default, skip_serializing_if = "Option::is_none")]
        pub rank_class: Option<String>,
        /// The level within the class; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub level: Option<u32>,
        /// The step within the level; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub step: Option<u32>,
    }
}

record! {
    /// One of a client's counters, such as gems, a wildcard count, or the vault's progress.
    pub struct Counter {
        /// The client's own name for the counter.
        pub counter: String,
        /// The counter's value.
        pub value: i64,
    }
}

record! {
    /// A reading of what the person holds in the client: the counters, and the cards where
    /// the client still writes them.
    pub struct LoggedInventory {
        /// Every whole-number counter the reading holds; empty when it holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub counters: Vec<Counter>,
        /// The cards the person owns; empty when the reading does not list them.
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
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The client whose log it is, such as `arena`.
        pub client: String,
        /// The client's version; absent when the log does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub client_version: Option<String>,
        /// The person's matches; empty when the log holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub matches: Vec<LoggedMatch>,
        /// The decks submitted to events; empty when the log holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub decks: Vec<LoggedDeck>,
        /// The drafts; empty when the log holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub drafts: Vec<LoggedDraft>,
        /// The rank readings; empty when the log holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub ranks: Vec<RankReading>,
        /// The readings of what the person holds; empty when the log holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub inventories: Vec<LoggedInventory>,
        /// How many lines the log had, not counting blank ones.
        pub lines: u32,
        /// How many messages the reader did not know or could not read.
        pub unknown: u32,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
