//! The person's games, kept in the core's local database, held in memory.
//!
//! Signed out, the companion saves nothing: what it reads lasts as long as the program
//! runs, and the window offers to download it. The database is the core's all the same,
//! so that saving a signed-in person's games, encrypted and synced, changes where it is
//! kept and not how.
//!
//! A log is read again from its top whenever it grows, and the same log is read again
//! after the companion restarts, so keeping is made safe to repeat: a match is kept under
//! the client's own id for it, a deck under a digest of its cards, a draft under a digest
//! of its first pick, and a rank, the counters, and the collection only when they differ
//! from the reading kept last. A match or a draft seen a second time is joined with what
//! was kept, since a client that restarts in the middle of one writes only the rest of it
//! to its new log.
//!
//! Rows are written as rows the service has not accepted, which is what they are: nothing
//! here sends them anywhere.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use riffle_core_api::{Code, Problem};
use riffle_core_api::{
    GameLog, LoggedDeck, LoggedDraft, LoggedGame, LoggedInventory, LoggedMatch, LoggedPick,
    RankReading,
};
use riffle_core_store::{FILES, Result as Stored, Row, Store, Tables};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::clients::Client;
use crate::{Error, Result};

pub const MATCHES: &str = "matches";
pub const DECKS: &str = "decks";
pub const DRAFTS: &str = "drafts";
pub const RANKS: &str = "rank_readings";
pub const COUNTERS: &str = "client_counters";
pub const COLLECTIONS: &str = "collection_snapshots";
/// Finished matches the person chose to share that have not been sent yet.
pub const UNSENT: &str = "unsent_matches";
/// The file in the companion's folder where earlier versions kept the person's games,
/// unencrypted.
const EARLIER: &str = "history.sqlite";

/// Something read from a client's log, with what it takes to know where it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept<T> {
    pub client: Client,
    /// When the companion first saw it, in milliseconds since the start of 1970 in UTC.
    pub seen_at: i64,
    /// The version of the core whose reader gave it.
    pub core_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_version: Option<String>,
    #[serde(flatten)]
    pub what: T,
}

/// A short name for some plain data that is the same wherever and whenever it is made.
pub fn digest(data: &impl Serialize) -> String {
    let bytes = serde_json::to_vec(data).expect("plain data is written as JSON");
    let hash = Sha256::digest(bytes);
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A game seen twice, as one: what the later reading knows, and what only the earlier did.
fn joined_game(old: &LoggedGame, new: &LoggedGame) -> LoggedGame {
    let mut opponent_cards = [&old.opponent_cards[..], &new.opponent_cards[..]].concat();
    opponent_cards.sort_unstable();
    opponent_cards.dedup();
    LoggedGame {
        number: new.number,
        on_the_play: new.on_the_play.or(old.on_the_play),
        won: new.won.or(old.won),
        turns: new.turns.max(old.turns),
        mulligans: new.mulligans.max(old.mulligans),
        deck: new.deck.clone().or_else(|| old.deck.clone()),
        opponent_cards,
    }
}

fn joined_pick(old: &LoggedPick, new: &LoggedPick) -> LoggedPick {
    let known = |new: &Vec<u32>, old: &Vec<u32>| if new.is_empty() { old } else { new }.clone();
    LoggedPick {
        pack: new.pack,
        pick: new.pick,
        shown: known(&new.shown, &old.shown),
        picked: known(&new.picked, &old.picked),
    }
}

/// Two lists of parts as one, each part under its key: a part in both is joined, and a
/// part in one is kept.
fn joined<T: Clone, K: Ord>(
    old: &[T],
    new: &[T],
    key: impl Fn(&T) -> K,
    join: impl Fn(&T, &T) -> T,
) -> Vec<T> {
    let mut parts: BTreeMap<K, T> = old.iter().map(|part| (key(part), part.clone())).collect();
    for part in new {
        let part = parts
            .get(&key(part))
            .map_or_else(|| part.clone(), |old| join(old, part));
        parts.insert(key(&part), part);
    }
    parts.into_values().collect()
}

fn joined_match(old: &LoggedMatch, new: &LoggedMatch) -> LoggedMatch {
    LoggedMatch {
        match_id: new.match_id.clone(),
        event: new.event.clone().or_else(|| old.event.clone()),
        started_at: old.started_at.or(new.started_at),
        won: new.won.or(old.won),
        games: joined(&old.games, &new.games, |game| game.number, joined_game),
    }
}

fn joined_draft(old: &LoggedDraft, new: &LoggedDraft) -> LoggedDraft {
    let place = |pick: &LoggedPick| (pick.pack, pick.pick);
    LoggedDraft {
        event: new.event.clone(),
        picks: joined(&old.picks, &new.picks, place, joined_pick),
    }
}

/// The name a draft is kept under: its event and the first pick the log holds of it.
fn draft_id(client: Client, draft: &LoggedDraft) -> Option<String> {
    let first = draft.picks.first()?;
    let cards = if first.shown.is_empty() {
        &first.picked
    } else {
        &first.shown
    };
    Some(digest(&(
        client,
        &draft.event,
        first.pack,
        first.pick,
        cards,
    )))
}

/// One reading of a log being kept, inside a transaction.
struct Keeping<'a> {
    tables: &'a Tables<'a>,
    client: Client,
    log: &'a GameLog,
    now: i64,
}

fn read<T: DeserializeOwned>(row: &Row) -> Stored<Kept<T>> {
    serde_json::from_str(&row.record).map_err(|error| {
        let detail = format!("{} {}: {error}", row.entity, row.id);
        Problem::new(Code::StoreUnavailable, "", &[("detail", detail.into())])
    })
}

/// A row the service has not accepted, which is every row here.
fn row<T: Serialize>(entity: &str, id: &str, kept: &Kept<T>) -> Row {
    Row {
        entity: entity.to_owned(),
        id: id.to_owned(),
        version: 0,
        number: 0,
        record: serde_json::to_string(kept).expect("a kept row is plain data"),
        base: None,
        deleted: false,
    }
}

impl Keeping<'_> {
    fn kept<T: DeserializeOwned>(&self, entity: &str, id: &str) -> Stored<Option<Kept<T>>> {
        let row = self.tables.row(entity, id)?;
        row.as_ref().map(read).transpose()
    }

    /// Keep something under an id, with the time it was first seen, and give it as it is
    /// kept. What is kept already and has not changed is not written again.
    fn keep<T>(&self, entity: &str, id: &str, before: Option<Kept<T>>, what: T) -> Stored<Kept<T>>
    where
        T: Serialize + PartialEq,
    {
        let seen_at = before.as_ref().map_or(self.now, |before| before.seen_at);
        if let Some(before) = before
            && before.what == what
        {
            return Ok(before);
        }
        let kept = Kept {
            client: self.client,
            seen_at,
            core_version: self.log.stamp.core_version.clone(),
            client_version: self.log.client_version.clone(),
            what,
        };
        self.tables.put_row(&row(entity, id, &kept))?;
        Ok(kept)
    }

    /// Keep something seen before or not, joined with what was kept of it.
    fn join<T>(&self, entity: &str, id: &str, new: &T, join: fn(&T, &T) -> T) -> Stored<Kept<T>>
    where
        T: Serialize + DeserializeOwned + PartialEq + Clone,
    {
        let before = self.kept::<T>(entity, id)?;
        let whole = before
            .as_ref()
            .map_or_else(|| new.clone(), |before| join(&before.what, new));
        self.keep(entity, id, before, whole)
    }

    /// Keep a reading of something that changes over time, when it differs from the
    /// reading of it kept last.
    fn note<T>(&self, entity: &str, series: &str, what: Option<&T>) -> Stored<()>
    where
        T: Serialize + DeserializeOwned + PartialEq + Clone,
    {
        let Some(what) = what else {
            return Ok(());
        };
        let series = format!("{}/{series}", self.client.code());
        let latest = format!("latest/{entity}/{series}");
        let last = match self.tables.meta(&latest)? {
            Some(id) => self.kept::<T>(entity, &id)?,
            None => None,
        };
        if last.is_none_or(|last| last.what != *what) {
            // Times sort as text for as long as they have thirteen digits, which they do
            // until the year 2286.
            let id = format!("{series}/{:013}", self.now);
            self.keep(entity, &id, None, what.clone())?;
            self.tables.set_meta(&latest, &id)?;
        }
        Ok(())
    }

    /// Keep everything a log holds, and give the matches first seen finished.
    fn all(&self) -> Stored<Vec<Kept<LoggedMatch>>> {
        let mut finished = Vec::new();
        for played in &self.log.matches {
            let id = &played.match_id;
            let was_finished = self
                .kept::<LoggedMatch>(MATCHES, id)?
                .is_some_and(|before| before.what.won.is_some());
            let now = self.join(MATCHES, id, played, joined_match)?;
            if now.what.won.is_some() && !was_finished {
                finished.push(now);
            }
        }
        for deck in &self.log.decks {
            let same = |old: &LoggedDeck, _: &LoggedDeck| old.clone();
            self.join(DECKS, &digest(&(self.client, deck)), deck, same)?;
        }
        for draft in &self.log.drafts {
            if let Some(id) = draft_id(self.client, draft) {
                self.join(DRAFTS, &id, draft, joined_draft)?;
            }
        }
        let ladders: BTreeMap<&str, &RankReading> = self
            .log
            .ranks
            .iter()
            .map(|reading| (reading.ladder.as_str(), reading))
            .collect();
        for (ladder, reading) in ladders {
            self.note(RANKS, ladder, Some(reading))?;
        }
        let last = |holds: fn(&LoggedInventory) -> bool| {
            self.log.inventories.iter().rev().find(|held| holds(held))
        };
        self.note(COUNTERS, "counters", last(|held| !held.counters.is_empty()))?;
        self.note(COLLECTIONS, "cards", last(|held| !held.cards.is_empty()))?;
        Ok(finished)
    }
}

/// The local database of the person's games.
pub struct History {
    store: Store,
}

impl History {
    /// A database that lasts as long as the value and is written nowhere.
    pub fn in_memory() -> Result<Self> {
        Ok(Self {
            store: Store::open(":memory:")?,
        })
    }

    /// Remove the games an earlier version saved in the companion's folder, overwriting
    /// them before the database's files are removed. A signed-out person's games were
    /// never synced, so they are kept nowhere else, and signed out nothing is saved.
    ///
    /// A database that cannot be opened to be overwritten still has its files removed,
    /// so that a stale file never keeps the companion from starting.
    pub fn remove_earlier(folder: &Path) -> Result<()> {
        let path = folder.join(EARLIER);
        if path.exists() {
            let name = path.to_str();
            let name = name.ok_or_else(|| Error::file(&path, "the path is not text"));
            let destroyed = name.and_then(|name| Ok(Store::destroy(name)?));
            if let Err(error) = destroyed {
                let shown = path.display();
                eprintln!("riffle-companion: {shown} is removed without overwriting: {error}");
                for suffix in FILES {
                    let mut file = OsString::from(&path);
                    file.push(suffix);
                    if let Err(error) = fs::remove_file(&file)
                        && error.kind() != ErrorKind::NotFound
                    {
                        return Err(Error::file(Path::new(&file), error));
                    }
                }
            }
        }
        Ok(())
    }

    /// Keep what a reading of a client's log holds, all of it or none of it. Gives the
    /// matches this reading was the first to see finished.
    pub fn keep(
        &mut self,
        client: Client,
        log: &GameLog,
        now: i64,
    ) -> Result<Vec<Kept<LoggedMatch>>> {
        let keep = |tables: &Tables| {
            Keeping {
                tables,
                client,
                log,
                now,
            }
            .all()
        };
        Ok(self.store.transaction(keep)?)
    }

    /// Every row of one kind, oldest first.
    pub fn rows<T: DeserializeOwned>(&mut self, entity: &str) -> Result<Vec<Kept<T>>> {
        let read = |tables: &Tables| tables.rows(entity)?.iter().map(read).collect();
        let mut kept: Vec<Kept<T>> = self.store.transaction(read)?;
        kept.sort_by_key(|kept| kept.seen_at);
        Ok(kept)
    }

    /// Put a finished match among those waiting to be sent.
    pub fn queue(&mut self, finished: &Kept<LoggedMatch>) -> Result<()> {
        let row = row(UNSENT, &finished.what.match_id, finished);
        Ok(self.store.transaction(|tables| tables.put_row(&row))?)
    }

    /// Take a match from those waiting to be sent.
    pub fn unqueue(&mut self, match_id: &str) -> Result<()> {
        Ok(self
            .store
            .transaction(|tables| tables.remove_row(UNSENT, match_id))?)
    }
}
