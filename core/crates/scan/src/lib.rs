//! The scanner's saved cards, written once for every app that scans, and the collection
//! files a person imports.
//!
//! A copy reaches a lot in two ways only: the scanner accepts it, or a person places it.
//! Nothing asked about or refused is saved on its own. A lot's quantity is the sum of the
//! ledger transactions that name it: a scan placed in a lot acquires a copy, and a
//! correction or a removal adjusts. Each scan names the lot its copy is in, so the two
//! exported files cannot disagree. A move is one transaction: its ledger transaction, the
//! scan's lot, and the lots it touches are written together or not at all. Every change is
//! queued in the local database for the service, through `riffle-core-sync`, and nothing
//! here sends it.
//!
//! The crate owns no clock: each change is given the moment it happens, with the offset of
//! the place it happens in, and makes its version 7 UUIDs from it.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod collections;
mod export;
mod games;
mod importing;
mod ledger;
mod moment;

use riffle_core_api::{
    Booked, Code, Gains, Holding, Imported, KeptSettings, Moment, Money, NameRow, NewScan, Problem,
    ProductRow, Recorded, Saved, ScanMode, ScanSettings, SessionSettings, Stamp, from_json,
    to_json,
};
use riffle_core_lists::Resolver;
use riffle_core_store::{Result, Store};
use riffle_core_sync as sync;

pub use collections::{match_collection, read_collection};
pub use export::{collection_csv, printings_file, read_printings, scan_trace_csv, search_tables};
pub use games::choices;
pub use ledger::MANUAL;

use moment::Time;

/// The key the local database keeps a scan session's settings under.
const SETTINGS: &str = "scan_settings";

/// The first problem of a step, as its error.
fn failed(problems: Vec<Problem>) -> Result<()> {
    problems.into_iter().next().map_or(Ok(()), Err)
}

/// The lots and scans a step left, or the problem that stopped it.
fn saved(read: Result<ledger::Read>) -> Saved {
    match read {
        Ok((lots, scans)) => Saved {
            stamp: Stamp::default(),
            lots,
            scans,
            problems: Vec::new(),
        },
        Err(problem) => Saved {
            problems: vec![problem],
            ..Saved::default()
        },
    }
}

/// The scan a change recorded or moved, or the problem that stopped it.
fn recorded(scan: Result<String>) -> Recorded {
    match scan {
        Ok(scan_id) => Recorded {
            stamp: Stamp::default(),
            scan_id: Some(scan_id),
            problems: Vec::new(),
        },
        Err(problem) => Recorded {
            problems: vec![problem],
            ..Recorded::default()
        },
    }
}

/// Do a step against the database at a path that holds one already.
fn existing<T>(database: &str, step: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
    step(&mut Store::open_existing(database)?)
}

/// Open the saved cards in the local database at a path, making it when there is none and
/// binding it to a space; finish any move of a copy that a crash cut short; and give the
/// lots and scans.
///
/// A move is one transaction, so this crate never leaves one half-written. A database
/// written before that may hold one, and opening puts it right at the moment given.
pub fn open(database: &str, space_id: &str, at: &Moment) -> Saved {
    saved(Store::open(database).and_then(|mut store| {
        failed(sync::begin(&mut store, space_id).problems)?;
        ledger::repair(&mut store, &Time::new(at)?)?;
        ledger::read(&mut store)
    }))
}

/// The lots that hold a copy and every scan, oldest first.
pub fn read(database: &str) -> Saved {
    saved(existing(database, ledger::read))
}

/// Record what the scanner decided about one card. An accepted card is saved as the
/// printing offered; a card asked about or refused is recorded, and nothing is saved until
/// a person places it.
pub fn record(database: &str, scan: &NewScan, at: &Moment) -> Recorded {
    recorded(existing(database, |store| {
        ledger::record(store, scan, &Time::new(at)?)
    }))
}

/// Save a scan's copy as a person says: an answer to a question, a correction, or a card
/// typed by hand. The copy leaves the lot it was in and joins the lot that matches.
pub fn place(database: &str, scan_id: &str, holding: &Holding, at: &Moment) -> Recorded {
    recorded(existing(database, |store| {
        ledger::place(store, scan_id, Some(holding), &Time::new(at)?)
    }))
}

/// Take a scan's copy out of the collection. The scan stays in the trace.
pub fn remove(database: &str, scan_id: &str, at: &Moment) -> Recorded {
    recorded(existing(database, |store| {
        ledger::place(store, scan_id, None, &Time::new(at)?)
    }))
}

/// What a count or a move wrote, or the problem that stopped it.
fn booked(step: Result<(Option<String>, Option<String>)>) -> Booked {
    match step {
        Ok((transaction_id, lot_id)) => Booked {
            stamp: Stamp::default(),
            transaction_id,
            lot_id,
            problems: Vec::new(),
        },
        Err(problem) => Booked {
            problems: vec![problem],
            ..Booked::default()
        },
    }
}

/// Add copies to a lot in the local database at a path, or take them from it, on a day,
/// with the money paid for them or got for them when the person gives it, as one ledger
/// transaction: an `acquire` of copies added, a `dispose` of copies taken. The money is the
/// whole amount, zero or more, which the lot's line states and a line of the person's `cash`
/// balances. The day is the moment's when none is given. A lot left with no copies is kept,
/// so a gain made on it can still name the card.
pub fn count_copies(
    database: &str,
    lot_id: &str,
    quantity: i32,
    paid: Option<&Money>,
    day: Option<&str>,
    at: &Moment,
) -> Booked {
    booked(existing(database, |store| {
        let quantity = i64::from(quantity);
        let id = ledger::count(store, lot_id, quantity, paid, day, &Time::new(at)?)?;
        Ok((Some(id), Some(lot_id.to_owned())))
    }))
}

/// Move copies from a lot in the local database at a path to the lot of a holding, opening
/// one when none holds it, or, with no holding, out of the collection, as one `adjust` that
/// states no money: a correction, not a sale. Copies already in the lot of the holding need
/// no change.
pub fn move_copies(
    database: &str,
    lot_id: &str,
    copies: u32,
    holding: Option<&Holding>,
    at: &Moment,
) -> Booked {
    booked(existing(database, |store| {
        ledger::shift(store, lot_id, copies, holding, &Time::new(at)?)
    }))
}

/// The gains and losses of every copy taken from the collection in the local database at a
/// path, as `ledger_gains` gives them for its ledger, each with what its lot's copies share.
pub fn collection_gains(database: &str) -> Gains {
    existing(database, ledger::collection_gains).unwrap_or_else(|problem| Gains {
        problems: vec![problem],
        ..Gains::default()
    })
}

/// What an import step did, or the problem that stopped it.
fn imported(step: Result<Imported>) -> Imported {
    step.unwrap_or_else(|problem| Imported {
        problems: vec![problem],
        ..Imported::default()
    })
}

/// Import a collection file for a game into the collection in the local database at a path:
/// read it, its purchase prices in the currency named where the file names none, as
/// `read_collection` does, match its rows against a release's names and products, made ready
/// in a resolver, as `match_collection` does, and keep the import, each row's outcome, and
/// the copies of the rows matched, at the cost the file states or none, as one transaction.
/// A file imported for the game already, and not undone, is refused.
#[allow(clippy::too_many_arguments)]
pub fn import_collection(
    database: &str,
    game: &str,
    text: &str,
    file_name: Option<String>,
    currency: Option<&str>,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
    at: &Moment,
) -> Imported {
    imported(existing(database, |store| {
        let at = Time::new(at)?;
        importing::import(
            store, game, text, file_name, currency, resolver, release, &at,
        )
    }))
}

/// What importing a collection file for a game into the local database at a path would do,
/// as `import_collection` would read and match it, with nothing kept: the import's id, how
/// its rows would be matched, how many copies it would add, and what the file said that would
/// not be read; or the problem that would refuse it.
pub fn preview_import(
    database: &str,
    game: &str,
    text: &str,
    currency: Option<&str>,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
) -> Imported {
    imported(existing(database, |store| {
        importing::preview(store, game, text, currency, resolver, release)
    }))
}

/// Match an import's rows that matched nothing, or more than one card, against a release
/// again, after a correction to the catalog, and add the copies of those that match now, as
/// one transaction.
pub fn rerun_import(
    database: &str,
    import_id: &str,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
    at: &Moment,
) -> Imported {
    imported(existing(database, |store| {
        importing::rerun(store, import_id, resolver, release, &Time::new(at)?)
    }))
}

/// Settle one row of an import to the card the person chose: its item, and, when they chose
/// a printing, the id of its product among the products given. A row waits for a choice when
/// it fit several cards, or when its set and number fit several printings of its card, whose
/// printing may be chosen again to correct it. Only that row changes, and its copies are
/// added, or moved to the printing chosen, by a transaction that names the import, so
/// undoing the import takes them back.
pub fn settle_import_row(
    database: &str,
    import_id: &str,
    row: u32,
    item_id: &str,
    product_id: Option<&str>,
    products: &[ProductRow],
    at: &Moment,
) -> Imported {
    imported(existing(database, |store| {
        let at = Time::new(at)?;
        importing::settle(store, import_id, row, item_id, product_id, products, &at)
    }))
}

/// Undo an import: take back every copy it added, as one transaction, and mark it undone.
/// When the collection no longer holds them all, nothing is done.
pub fn undo_import(database: &str, import_id: &str, at: &Moment) -> Imported {
    imported(existing(database, |store| {
        importing::undo(store, import_id, &Time::new(at)?)
    }))
}

/// The settings a session starts with on a device that has kept none: ask on a thin lead,
/// with no locks, listing up to three printings, and save copies in the normal finish with
/// no condition.
fn usual_settings() -> SessionSettings {
    SessionSettings {
        scan: ScanSettings {
            mode: ScanMode::Ask,
            set_lock: None,
            language_lock: None,
            candidates: 3,
        },
        finish: "normal".to_owned(),
        condition: None,
        welcomed: false,
    }
}

fn kept(settings: SessionSettings, problem: Option<Problem>) -> KeptSettings {
    KeptSettings {
        stamp: Stamp::default(),
        settings,
        problems: problem.into_iter().collect(),
    }
}

/// The settings the local database at a path keeps for a scan session: the usual ones
/// until a session keeps its own, and when what was kept cannot be read.
pub fn settings(database: &str) -> KeptSettings {
    let read = existing(database, |store| {
        store.transaction(|tables| tables.meta(SETTINGS))
    });
    match read.map(|text| text.map(|text| from_json(&text))) {
        Ok(None) => kept(usual_settings(), None),
        Ok(Some(Ok(settings))) => kept(settings, None),
        Ok(Some(Err(_))) => {
            let unreadable = Problem::new(Code::ScanSettingsUnreadable, "", &[]);
            kept(usual_settings(), Some(unreadable))
        }
        Err(problem) => kept(usual_settings(), Some(problem)),
    }
}

/// Keep a scan session's settings in the local database at a path, for the next time the
/// app is opened. They are the device's own and are never synced. Gives the settings, with
/// a problem when they could not be kept.
pub fn keep_settings(database: &str, settings: &SessionSettings) -> KeptSettings {
    let text = to_json(settings);
    let done = existing(database, |store| {
        store.transaction(|tables| tables.set_meta(SETTINGS, &text))
    });
    kept(settings.clone(), done.err())
}
