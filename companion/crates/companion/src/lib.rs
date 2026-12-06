//! Riffle's desktop companion, without its window.
//!
//! The companion follows the log a game client writes on the person's own computer, reads
//! it with the core's reader, keeps the person's matches, decks, drafts, ranks, and
//! collection in the core's local database, and says what they add up to. A window shows
//! what [`Companion::view`] gives and calls [`Companion::step`] to look at the logs again;
//! everything else is here and runs without one.
//!
//! What it holds to:
//!
//! - It opens only the files [`Companion::paths`] lists, and it only reads a client's log.
//! - A client is read only where the built-in permissions allow it, and the same file
//!   decides whether anything may be shown during play.
//! - Nothing is sent anywhere unless the person turned sharing on, the client's publisher
//!   allows it, and a [`Service`] was given. What is sent is a finished match as the core's
//!   reader gives it, which names no account, player, or computer.
//!
//! The crate owns no clock and no network. A host gives the time with each step and, when
//! the person is signed in, the service to send to.

pub mod analysis;
pub mod catalog;
pub mod clients;
pub mod history;
pub mod overlay;
pub mod permissions;
pub mod settings;
pub mod tail;

use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use riffle_core_api::{
    Code, LoggedDraft, LoggedInventory, LoggedMatch, Problem, RankReading, VERSION as CORE_VERSION,
    Value,
};
use serde::Serialize;

use analysis::Records;
use catalog::{Catalog, Completion};
use clients::{Client, System, default_log};
use history::{COLLECTIONS, COUNTERS, DRAFTS, History, Kept, MATCHES, RANKS, UNSENT};
use overlay::{Live, Overlay};
use permissions::{Allowed, Permissions};
use settings::Settings;
use tail::{Change, Tail};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The largest log that is read. A log is read whole each time it grows, so its size is
/// also the memory the companion needs for it.
pub const LOG_LIMIT: u64 = 256 << 20;

/// The share of its time the companion may spend reading logs, so that a long log costs a
/// running game a bounded part of one processor.
const WORK_SHARE: u32 = 10;

#[derive(Debug)]
pub enum Error {
    /// A file could not be read or written.
    File { path: PathBuf, detail: String },
    /// The local database gave a problem.
    Store(Problem),
}

impl Error {
    fn file(path: &Path, error: impl Display) -> Self {
        Self::File {
            path: path.to_owned(),
            detail: error.to_string(),
        }
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, detail } => write!(f, "{}: {detail}", path.display()),
            Self::Store(problem) => match problem.params.get("detail") {
                Some(Value::Text(detail)) => write!(f, "the local database: {detail}"),
                _ => write!(f, "the local database: {}", problem.code),
            },
        }
    }
}

impl std::error::Error for Error {}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Self {
        Self::Store(problem)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Riffle's service, as far as the companion sends to it.
pub trait Service: Send {
    /// Send one finished match the person chose to share. A match that could not be sent
    /// is sent again later, so taking the same match twice must be harmless.
    fn send(&mut self, shared: &Kept<LoggedMatch>) -> std::result::Result<(), String>;
}

/// How long to wait before looking at the logs again, after a look that took `worked`:
/// the usual wait, or longer when reading took long enough to pass its share of the time.
pub fn rest(usual: Duration, worked: Duration) -> Duration {
    usual.max(worked * (WORK_SHARE - 1))
}

/// The folders the companion works in.
#[derive(Clone, Debug)]
pub struct Folders {
    /// The person's home folder, under which clients keep their logs.
    pub home: PathBuf,
    /// The companion's own folder: its settings, its database, and any catalog files.
    pub data: PathBuf,
}

impl Folders {
    fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    fn history(&self) -> PathBuf {
        self.data.join("history.sqlite")
    }

    fn catalog(&self, client: Client) -> PathBuf {
        let file = format!("{}.json", client.code());
        self.data.join("catalog").join(file)
    }
}

/// How a client's log stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "detail", rename_all = "snake_case")]
pub enum LogState {
    /// The client's publisher has not allowed its log to be read.
    NotAllowed,
    /// No path was named, and this system has no usual place for the log.
    NoUsualPlace,
    Missing,
    TooLarge,
    Unreadable(String),
    Following,
}

/// One client: where its log is, how the log stands, and what the last reading held.
struct Followed {
    client: Client,
    allowed: Allowed,
    tail: Option<Tail>,
    named: bool,
    state: LogState,
    log: Vec<u8>,
    client_version: Option<String>,
    lines: u32,
    unknown: u32,
    detailed_logs_off: bool,
    live: Option<Live>,
}

impl Followed {
    fn new(client: Client, allowed: Allowed, settings: &Settings, place: Option<PathBuf>) -> Self {
        let named = settings.logs.get(&client);
        let path = named.cloned().or(place).filter(|_| allowed.read_log);
        let state = match (&path, allowed.read_log) {
            (_, false) => LogState::NotAllowed,
            (None, true) => LogState::NoUsualPlace,
            (Some(_), true) => LogState::Missing,
        };
        Self {
            client,
            allowed,
            tail: path.map(|path| Tail::new(path, LOG_LIMIT)),
            named: named.is_some(),
            state,
            log: Vec::new(),
            client_version: None,
            lines: 0,
            unknown: 0,
            detailed_logs_off: false,
            live: None,
        }
    }

    /// Look at the log once. Gives whether it has lines that were not read before, and
    /// whether anything about it changed.
    fn look(&mut self) -> (bool, bool) {
        let Some(tail) = &mut self.tail else {
            return (false, false);
        };
        let (state, grew) = match tail.look() {
            Ok(Change::Missing) => (LogState::Missing, false),
            Ok(Change::TooLarge) => (LogState::TooLarge, false),
            Ok(Change::Same) => (LogState::Following, false),
            Ok(Change::Fresh(lines)) => {
                self.log = lines;
                (LogState::Following, true)
            }
            Ok(Change::More(lines)) => {
                self.log.extend(lines);
                (LogState::Following, true)
            }
            Err(error) => (LogState::Unreadable(error.to_string()), false),
        };
        if state != LogState::Following {
            // A log that cannot be read says nothing about what is under way.
            self.log = Vec::new();
            self.live = None;
        }
        let changed = grew || state != self.state;
        self.state = state;
        (grew, changed)
    }
}

/// A file the companion opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Opened {
    pub path: PathBuf,
    pub what: &'static str,
    pub written: bool,
}

/// One client as the window shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ClientView {
    pub client: Client,
    pub allowed: Allowed,
    pub log: Option<PathBuf>,
    /// Whether the person named the log's path. Otherwise it is the usual place.
    pub log_named: bool,
    #[serde(flatten)]
    pub state: LogState,
    pub client_version: Option<String>,
    /// The lines the last reading had, and how many of the client's messages among them
    /// the reader did not know.
    pub lines: u32,
    pub unknown: u32,
    pub detailed_logs_off: bool,
}

/// The latest reading of the person's collection.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CollectionView {
    pub seen_at: i64,
    pub cards: usize,
    pub copies: u64,
    /// Each set's completion, when there is a catalog to count against.
    pub sets: Vec<Completion>,
    pub catalog_release: Option<String>,
    pub catalog_cards: Option<usize>,
}

/// Whether finished matches are sent to Riffle, and each thing that takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SharingView {
    pub chosen: bool,
    pub signed_in: bool,
    pub waiting: usize,
}

/// Everything the window shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub companion_version: &'static str,
    pub core_version: &'static str,
    pub clients: Vec<ClientView>,
    pub records: Records,
    /// The newest first.
    pub matches: Vec<Kept<LoggedMatch>>,
    pub drafts: Vec<Kept<LoggedDraft>>,
    pub ranks: Vec<Kept<RankReading>>,
    pub counters: Option<Kept<LoggedInventory>>,
    pub collection: Option<CollectionView>,
    /// The names of the cards above, where a catalog has them.
    pub names: BTreeMap<u32, String>,
    pub sharing: SharingView,
    pub tournament_mode: bool,
    pub paths: Vec<Opened>,
}

pub struct Companion {
    folders: Folders,
    system: Option<System>,
    permissions: Permissions,
    settings: Settings,
    history: History,
    catalogs: BTreeMap<Client, Catalog>,
    followed: Vec<Followed>,
    service: Option<Box<dyn Service>>,
}

impl Companion {
    /// Open the companion in its folders. `system` decides the usual place of each
    /// client's log, and `service` is where shared matches go, when the person is signed
    /// in.
    pub fn open(
        folders: Folders,
        system: Option<System>,
        permissions: Permissions,
        service: Option<Box<dyn Service>>,
    ) -> Result<Self> {
        fs::create_dir_all(&folders.data).map_err(|error| Error::file(&folders.data, error))?;
        only_the_person(&folders.data)?;
        let settings = Settings::load(&folders.settings())?;
        let history = folders.history();
        let history =
            History::open(history.to_str().ok_or_else(|| {
                Error::file(&history, "the path is not text the database can take")
            })?)?;
        let mut catalogs = BTreeMap::new();
        for client in Client::ALL {
            if let Some(catalog) = Catalog::load(&folders.catalog(client))? {
                catalogs.insert(client, catalog);
            }
        }
        let mut companion = Self {
            folders,
            system,
            permissions,
            settings,
            history,
            catalogs,
            followed: Vec::new(),
            service,
        };
        companion.followed = Client::ALL.map(|client| companion.follow(client)).into();
        if !Client::ALL
            .into_iter()
            .any(|client| companion.shares(client))
        {
            companion.history.unqueue(None)?;
        }
        Ok(companion)
    }

    fn follow(&self, client: Client) -> Followed {
        let usual = self
            .system
            .map(|system| default_log(client, system, &self.folders.home));
        Followed::new(client, self.permissions.of(client), &self.settings, usual)
    }

    /// Whether a client's finished matches are sent: the person chose it, the publisher
    /// allows it, and there is a service to send to.
    fn shares(&self, client: Client) -> bool {
        self.settings.sharing.matches
            && self.permissions.of(client).upload
            && self.service.is_some()
    }

    /// Look at every client's log once, at a time given in milliseconds since the start
    /// of 1970 in UTC, and keep what is new. Gives whether anything changed.
    pub fn step(&mut self, now: i64) -> Result<bool> {
        let mut changed = false;
        for at in 0..self.followed.len() {
            let (grew, differs) = self.followed[at].look();
            changed |= differs;
            if grew {
                self.read(at, now)?;
            }
        }
        changed |= self.send()?;
        Ok(changed)
    }

    /// Read one client's log from its top and keep what it holds.
    fn read(&mut self, at: usize, now: i64) -> Result<()> {
        let client = self.followed[at].client;
        let log = client.read(&self.followed[at].log);
        let finished = self.history.keep(client, &log, now)?;
        if self.shares(client) {
            finished
                .iter()
                .try_for_each(|finished| self.history.queue(finished))?;
        }
        let off = Code::ImportsDetailedLogsOff.as_str();
        let followed = &mut self.followed[at];
        followed.live = overlay::live(&log);
        followed.detailed_logs_off = log.problems.iter().any(|problem| problem.code == off);
        followed.client_version = log.client_version;
        (followed.lines, followed.unknown) = (log.lines, log.unknown);
        Ok(())
    }

    /// Send the matches that wait, oldest first, stopping at the first the service does
    /// not take; it is sent again at a later step. Gives whether any was sent.
    fn send(&mut self) -> Result<bool> {
        let Some(service) = &mut self.service else {
            return Ok(false);
        };
        let mut sent = false;
        for waiting in self.history.rows::<LoggedMatch>(UNSENT)? {
            if service.send(&waiting).is_err() {
                break;
            }
            self.history.unqueue(Some(&waiting.what.match_id))?;
            sent = true;
        }
        Ok(sent)
    }

    /// What the overlay holds: the first client with anything to show, or else how the
    /// first client's overlay stands.
    pub fn overlay(&self) -> Overlay {
        let shown = |followed: &Followed| {
            overlay::overlay(
                &followed.allowed.live,
                self.settings.tournament_mode,
                followed.live.as_ref(),
                self.catalogs.get(&followed.client),
            )
        };
        let mut overlays = self.followed.iter().map(shown);
        let first = overlays.next().unwrap_or(Overlay::Forbidden);
        if first.shows() {
            first
        } else {
            overlays.find(Overlay::shows).unwrap_or(first)
        }
    }

    /// Whether any client's publisher allows an overlay, so that there is any use in a
    /// window for one.
    pub fn may_overlay(&self) -> bool {
        self.followed
            .iter()
            .any(|followed| followed.allowed.live.allowed)
    }

    pub fn set_tournament_mode(&mut self, on: bool) -> Result<()> {
        self.settings.tournament_mode = on;
        self.settings.save(&self.folders.settings())
    }

    /// Name the path of a client's log, or go back to the usual place for it.
    pub fn set_log(&mut self, client: Client, path: Option<PathBuf>) -> Result<()> {
        match path {
            Some(path) => self.settings.logs.insert(client, path),
            None => self.settings.logs.remove(&client),
        };
        self.settings.save(&self.folders.settings())?;
        let followed = self.follow(client);
        if let Some(old) = self.followed.iter_mut().find(|old| old.client == client) {
            *old = followed;
        }
        Ok(())
    }

    /// Every file the companion opens. The database's own journal files beside it are the
    /// database's.
    pub fn paths(&self) -> Vec<Opened> {
        let own = [
            (self.folders.settings(), "settings", true),
            (self.folders.history(), "database", true),
        ];
        let catalogs = Client::ALL.map(|client| (self.folders.catalog(client), "catalog", false));
        let logs = self.followed.iter().filter_map(|followed| {
            let tail = followed.tail.as_ref()?;
            Some((tail.path().to_owned(), "log", false))
        });
        let opened = |(path, what, written)| Opened {
            path,
            what,
            written,
        };
        own.into_iter()
            .chain(catalogs)
            .chain(logs)
            .map(opened)
            .collect()
    }

    /// Everything the window shows, read from the database.
    pub fn view(&mut self) -> Result<View> {
        let mut matches = self.history.rows::<LoggedMatch>(MATCHES)?;
        matches.sort_by_key(|kept| std::cmp::Reverse(kept.what.started_at.unwrap_or(kept.seen_at)));
        let drafts = self.history.rows::<LoggedDraft>(DRAFTS)?;
        let records = analysis::records(&matches);
        let held = self.history.rows::<LoggedInventory>(COLLECTIONS)?.pop();
        let catalog = held
            .as_ref()
            .and_then(|held| self.catalogs.get(&held.client));
        let collection = held.as_ref().map(|held| CollectionView {
            seen_at: held.seen_at,
            cards: held.what.cards.len(),
            copies: held
                .what
                .cards
                .iter()
                .map(|card| u64::from(card.count))
                .sum(),
            sets: catalog.map_or_else(Vec::new, |catalog| catalog.completion(&held.what.cards)),
            catalog_release: catalog.and_then(|catalog| catalog.release.clone()),
            catalog_cards: catalog.map(Catalog::len),
        });

        let in_decks = records
            .decks
            .iter()
            .flat_map(|deck| &deck.main)
            .map(|card| card.card);
        let in_games = matches.iter().flat_map(|kept| &kept.what.games);
        let in_drafts = drafts.iter().flat_map(|kept| &kept.what.picks);
        let shown = in_drafts.flat_map(|pick| pick.shown.iter().chain(&pick.picked));
        let cards = in_decks
            .chain(in_games.flat_map(|game| &game.opponent_cards).copied())
            .chain(shown.copied());
        let catalogs = self.catalogs.values();
        let name = |card| {
            let named = catalogs
                .clone()
                .find_map(|catalog| catalog::named(Some(catalog), card).name);
            Some((card, named?))
        };
        let names = cards.filter_map(name).collect();

        let client = |followed: &Followed| ClientView {
            client: followed.client,
            allowed: followed.allowed.clone(),
            log: followed.tail.as_ref().map(|tail| tail.path().to_owned()),
            log_named: followed.named,
            state: followed.state.clone(),
            client_version: followed.client_version.clone(),
            lines: followed.lines,
            unknown: followed.unknown,
            detailed_logs_off: followed.detailed_logs_off,
        };
        Ok(View {
            companion_version: VERSION,
            core_version: CORE_VERSION,
            clients: self.followed.iter().map(client).collect(),
            records,
            names,
            drafts,
            ranks: self.history.rows(RANKS)?,
            counters: self.history.rows(COUNTERS)?.pop(),
            collection,
            sharing: SharingView {
                chosen: self.settings.sharing.matches,
                signed_in: self.service.is_some(),
                waiting: self.history.rows::<LoggedMatch>(UNSENT)?.len(),
            },
            tournament_mode: self.settings.tournament_mode,
            paths: self.paths(),
            matches,
        })
    }
}

/// Keep a folder to the person whose it is, where the system has such a thing.
fn only_the_person(folder: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let own = fs::Permissions::from_mode(0o700);
        fs::set_permissions(folder, own).map_err(|error| Error::file(folder, error))?;
    }
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_that_takes_long_makes_the_next_look_wait_in_proportion() {
        let second = Duration::from_secs(1);
        assert_eq!(rest(second, Duration::from_millis(20)), second);
        assert_eq!(
            rest(second, Duration::from_millis(500)),
            Duration::from_millis(4500)
        );
    }
}
