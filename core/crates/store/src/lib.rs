//! The local database a signed-in device keeps.
//!
//! It is a cache of the person's own rows as the device shows them, the queue of changes
//! the service has not accepted yet, and tables derived from the rows: each lot's ledger
//! entries, the lots a split or a merge used up, and each list's current version. The
//! service holds every saved row, so the whole database can be thrown away and downloaded
//! again.
//!
//! What it owns on every host is one SQLite database at a path the host gives, and nothing
//! else: no network, no clock, and no key. On a phone, a tablet, and a desktop the path is
//! a file. In a browser it is a name in whatever storage the page gave SQLite. The rows in
//! it are not encrypted here; keeping the file from other programs is the host's work.
//! What is deleted from it is overwritten, so a row removed, and a database emptied by
//! signing out, leaves nothing of the person's in the bytes that remain.
//!
//! This crate holds the tables and how they are read and written. What a change means is
//! the `sync` crate's.

use std::ffi::CString;
use std::fmt::Display;

use riffle_core_api::{Code, Problem};
use rusqlite::{Connection, OptionalExtension, Transaction, ffi, params};

/// The version of the tables this core reads and writes, kept in the database itself.
const SCHEMA: u32 = 1;

const TABLES: &str = "
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE rows (
    entity TEXT NOT NULL,
    id TEXT NOT NULL,
    version INTEGER NOT NULL,
    number INTEGER NOT NULL,
    record TEXT NOT NULL,
    base TEXT,
    deleted INTEGER NOT NULL,
    PRIMARY KEY (entity, id)
) STRICT, WITHOUT ROWID;

CREATE TABLE queue (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    change_id TEXT NOT NULL UNIQUE,
    entity TEXT NOT NULL,
    row_id TEXT NOT NULL,
    operation TEXT NOT NULL,
    needs TEXT,
    sent TEXT
) STRICT;
CREATE INDEX queue_row ON queue (entity, row_id);

CREATE TABLE lot_entries (
    transaction_id TEXT NOT NULL,
    line INTEGER NOT NULL,
    holding_id TEXT NOT NULL,
    qty INTEGER NOT NULL,
    PRIMARY KEY (transaction_id, line)
) STRICT, WITHOUT ROWID;
CREATE INDEX lot_entries_holding ON lot_entries (holding_id);

CREATE TABLE consumed (
    holding_id TEXT PRIMARY KEY,
    transaction_id TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE heads (
    list_id TEXT PRIMARY KEY,
    version_id TEXT NOT NULL,
    number INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE notices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    entity TEXT NOT NULL,
    row_id TEXT NOT NULL,
    detail TEXT NOT NULL
) STRICT;
";

/// Every table, for emptying the database.
const NAMES: [&str; 7] = [
    "meta",
    "rows",
    "queue",
    "lot_entries",
    "consumed",
    "heads",
    "notices",
];

pub type Result<T> = std::result::Result<T, Problem>;

fn unavailable(detail: impl Display) -> Problem {
    let params = [("detail", detail.to_string().into())];
    Problem::new(Code::StoreUnavailable, "", &params)
}

/// One row as the device keeps it.
///
/// `version` is the version the service last accepted, and 0 for a row it has not accepted
/// yet. `number` is the place in the space's sequence where that version was accepted.
/// `record` is the row as the device shows it, with the device's own unsent edits, and
/// `base` is the row as the service last accepted it. Both are JSON objects. `deleted`
/// marks a row the device deleted and the service has not yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entity: String,
    pub id: String,
    pub version: u32,
    pub number: u64,
    pub record: String,
    pub base: Option<String>,
    pub deleted: bool,
}

/// One change waiting for the service.
///
/// `needs` names a change that must be accepted before this one is sent. `sent` holds the
/// record as it was sent, from the moment it is handed over until it is answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Queued {
    pub position: i64,
    pub change_id: String,
    pub entity: String,
    pub row_id: String,
    pub operation: String,
    pub needs: Option<String>,
    pub sent: Option<String>,
}

/// Something the person should be told, kept until they dismiss it.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: u32,
    pub kind: String,
    pub entity: String,
    pub row_id: String,
    pub detail: String,
}

/// Keep the browser's databases in the origin's private file system, where they outlast
/// the page, instead of in memory. Every database opened afterwards by a path is kept
/// there under that path.
///
/// The browser lends the file system to SQLite only in a dedicated worker in a secure
/// context, so a page runs the core in a worker to keep its database; anywhere else this
/// is a problem and databases stay in memory. One worker at a time may hold the files.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub async fn keep_in_browser() -> Result<()> {
    use sqlite_wasm_vfs::sahpool::{OpfsSAHPoolCfgBuilder, install};
    let pool = OpfsSAHPoolCfgBuilder::new().directory("riffle").build();
    let installed = install::<sqlite_wasm_rs::WasmOsCallback>(&pool, true).await;
    installed.map(drop).map_err(unavailable)
}

/// An open local database.
pub struct Store {
    connection: Connection,
}

impl Store {
    /// Open the database at a path, making it and its tables when it is new. The path
    /// `:memory:` is a database that lasts as long as the value.
    pub fn open(path: &str) -> Result<Self> {
        let connection = Connection::open(path).map_err(unavailable)?;
        connection
            .pragma_update(None, "secure_delete", true)
            .map_err(unavailable)?;
        let version: u32 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(unavailable)?;
        if version > SCHEMA {
            let params = [("what", "store".into()), ("name", version.into())];
            return Err(Problem::new(Code::UpdateRequired, "", &params));
        }
        if version == 0 {
            let made = format!("BEGIN; {TABLES} PRAGMA user_version = {SCHEMA}; COMMIT;");
            connection.execute_batch(&made).map_err(unavailable)?;
        }
        Ok(Self { connection })
    }

    /// Remove the database at a path with everything in it, as signing out does.
    pub fn destroy(path: &str) -> Result<()> {
        // Emptying comes first, and overwrites what it deletes, so that a host whose
        // storage cannot remove a file is left with nothing of the person's in it.
        Self::open(path)?.transaction(|tables| tables.wipe())?;
        for suffix in ["", "-journal", "-wal", "-shm"] {
            remove(&format!("{path}{suffix}"))?;
        }
        Ok(())
    }

    /// Do some work as one transaction: all of it is kept, or, when it gives a problem,
    /// none of it.
    pub fn transaction<T>(&mut self, work: impl FnOnce(&Tables) -> Result<T>) -> Result<T> {
        let transaction = self.connection.transaction().map_err(unavailable)?;
        let done = work(&Tables {
            transaction: &transaction,
        })?;
        transaction.commit().map_err(unavailable)?;
        Ok(done)
    }
}

/// Remove a file, when it is there, through the storage SQLite opens its databases in: the
/// disk on a device, and in a browser its memory or the origin's private file system, whose
/// pool empties the file and keeps the slot that held it.
fn remove(file: &str) -> Result<()> {
    let name = CString::new(file).map_err(unavailable)?;
    // SAFETY: with no name, `sqlite3_vfs_find` gives the default VFS, which stays registered
    // while the store is used; the store has opened a database already, so SQLite is set up.
    // Each method is given the VFS it belongs to and a name that outlives the call.
    let code = unsafe {
        let vfs = ffi::sqlite3_vfs_find(std::ptr::null());
        let (Some(access), Some(delete)) = ((*vfs).xAccess, (*vfs).xDelete) else {
            return Err(unavailable("the storage cannot remove a file"));
        };
        let mut exists = 0;
        match access(
            vfs,
            name.as_ptr(),
            ffi::SQLITE_ACCESS_EXISTS,
            &raw mut exists,
        ) {
            ffi::SQLITE_OK if exists != 0 => delete(vfs, name.as_ptr(), 1),
            code => code,
        }
    };
    if code == ffi::SQLITE_OK {
        Ok(())
    } else {
        Err(unavailable(ffi::Error::new(code)))
    }
}

/// The tables, inside a transaction.
pub struct Tables<'a> {
    transaction: &'a Transaction<'a>,
}

fn row(found: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        entity: found.get(0)?,
        id: found.get(1)?,
        version: found.get(2)?,
        number: found.get::<_, i64>(3)?.cast_unsigned(),
        record: found.get(4)?,
        base: found.get(5)?,
        deleted: found.get(6)?,
    })
}

fn queued(found: &rusqlite::Row) -> rusqlite::Result<Queued> {
    Ok(Queued {
        position: found.get(0)?,
        change_id: found.get(1)?,
        entity: found.get(2)?,
        row_id: found.get(3)?,
        operation: found.get(4)?,
        needs: found.get(5)?,
        sent: found.get(6)?,
    })
}

const ROW: &str = "SELECT entity, id, version, number, record, base, deleted FROM rows";
const QUEUED: &str =
    "SELECT position, change_id, entity, row_id, operation, needs, sent FROM queue";

impl Tables<'_> {
    fn run(&self, sql: &str, values: impl rusqlite::Params) -> Result<usize> {
        let mut statement = self.transaction.prepare_cached(sql).map_err(unavailable)?;
        statement.execute(values).map_err(unavailable)
    }

    fn all<T>(
        &self,
        sql: &str,
        values: impl rusqlite::Params,
        read: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.transaction.prepare_cached(sql).map_err(unavailable)?;
        let found = statement.query_map(values, read).map_err(unavailable)?;
        found.collect::<rusqlite::Result<_>>().map_err(unavailable)
    }

    fn one<T>(
        &self,
        sql: &str,
        values: impl rusqlite::Params,
        read: impl FnOnce(&rusqlite::Row) -> rusqlite::Result<T>,
    ) -> Result<Option<T>> {
        let mut statement = self.transaction.prepare_cached(sql).map_err(unavailable)?;
        let found = statement.query_row(values, read).optional();
        found.map_err(unavailable)
    }

    /// A fact about the database itself, such as the space it holds.
    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        let sql = "SELECT value FROM meta WHERE key = ?1";
        self.one(sql, [key], |found| found.get(0))
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)";
        self.run(sql, [key, value]).map(drop)
    }

    pub fn row(&self, entity: &str, id: &str) -> Result<Option<Row>> {
        let sql = format!("{ROW} WHERE entity = ?1 AND id = ?2");
        self.one(&sql, [entity, id], row)
    }

    /// Every row of an entity, in the order of their identifiers.
    pub fn rows(&self, entity: &str) -> Result<Vec<Row>> {
        let sql = format!("{ROW} WHERE entity = ?1 ORDER BY id");
        self.all(&sql, [entity], row)
    }

    /// Every row, by entity and then by identifier.
    pub fn every_row(&self) -> Result<Vec<Row>> {
        self.all(&format!("{ROW} ORDER BY entity, id"), [], row)
    }

    /// Write a row, in place of any row with its entity and identifier.
    pub fn put_row(&self, row: &Row) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO rows (entity, id, version, number, record, base, deleted)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
        let number = row.number.cast_signed();
        let values = params![
            row.entity,
            row.id,
            row.version,
            number,
            row.record,
            row.base,
            row.deleted
        ];
        self.run(sql, values).map(drop)
    }

    pub fn remove_row(&self, entity: &str, id: &str) -> Result<()> {
        let sql = "DELETE FROM rows WHERE entity = ?1 AND id = ?2";
        self.run(sql, [entity, id]).map(drop)
    }

    /// Add a change to the end of the queue.
    pub fn enqueue(
        &self,
        change_id: &str,
        entity: &str,
        row_id: &str,
        operation: &str,
        needs: Option<&str>,
    ) -> Result<()> {
        let sql = "INSERT INTO queue (change_id, entity, row_id, operation, needs)
                   VALUES (?1, ?2, ?3, ?4, ?5)";
        let values = params![change_id, entity, row_id, operation, needs];
        self.run(sql, values).map(drop)
    }

    /// The whole queue, oldest first.
    pub fn queue(&self) -> Result<Vec<Queued>> {
        self.all(&format!("{QUEUED} ORDER BY position"), [], queued)
    }

    /// The changes waiting for one row, oldest first.
    pub fn queued_for(&self, entity: &str, row_id: &str) -> Result<Vec<Queued>> {
        let sql = format!("{QUEUED} WHERE entity = ?1 AND row_id = ?2 ORDER BY position");
        self.all(&sql, [entity, row_id], queued)
    }

    pub fn queued(&self, change_id: &str) -> Result<Option<Queued>> {
        let sql = format!("{QUEUED} WHERE change_id = ?1");
        self.one(&sql, [change_id], queued)
    }

    /// Keep the record a change was sent with, or forget it so the change is sent afresh.
    pub fn set_sent(&self, position: i64, record: Option<&str>) -> Result<()> {
        let sql = "UPDATE queue SET sent = ?2 WHERE position = ?1";
        self.run(sql, params![position, record]).map(drop)
    }

    pub fn set_operation(&self, position: i64, operation: &str) -> Result<()> {
        let sql = "UPDATE queue SET operation = ?2 WHERE position = ?1";
        self.run(sql, params![position, operation]).map(drop)
    }

    /// Let a change be sent without waiting for the change it needed.
    pub fn release(&self, position: i64) -> Result<()> {
        let sql = "UPDATE queue SET needs = NULL WHERE position = ?1";
        self.run(sql, [position]).map(drop)
    }

    pub fn dequeue(&self, position: i64) -> Result<()> {
        self.run("DELETE FROM queue WHERE position = ?1", [position])
            .map(drop)
    }

    /// Record what a ledger transaction adds to and takes from each lot it names.
    pub fn put_entries(&self, transaction_id: &str, entries: &[(String, i64)]) -> Result<()> {
        self.remove_entries(transaction_id)?;
        let sql = "INSERT INTO lot_entries (transaction_id, line, holding_id, qty)
                   VALUES (?1, ?2, ?3, ?4)";
        for (line, (holding, qty)) in (0_u32..).zip(entries) {
            self.run(sql, params![transaction_id, line, holding, qty])?;
        }
        Ok(())
    }

    /// Forget a ledger transaction's entries and the lots it used up.
    pub fn remove_entries(&self, transaction_id: &str) -> Result<()> {
        let entries = "DELETE FROM lot_entries WHERE transaction_id = ?1";
        self.run(entries, [transaction_id])?;
        let consumed = "DELETE FROM consumed WHERE transaction_id = ?1";
        self.run(consumed, [transaction_id]).map(drop)
    }

    /// How many copies a lot holds: the sum of its entries.
    pub fn quantity(&self, holding_id: &str) -> Result<i64> {
        let sql = "SELECT coalesce(sum(qty), 0) FROM lot_entries WHERE holding_id = ?1";
        let quantity = self.one(sql, [holding_id], |found| found.get(0))?;
        Ok(quantity.unwrap_or(0))
    }

    /// Whether any ledger entry names a lot.
    pub fn named(&self, holding_id: &str) -> Result<bool> {
        let sql = "SELECT 1 FROM lot_entries WHERE holding_id = ?1 LIMIT 1";
        Ok(self.one(sql, [holding_id], |_| Ok(()))?.is_some())
    }

    /// Mark a lot as used up by a split or a merge.
    pub fn consume(&self, holding_id: &str, transaction_id: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO consumed (holding_id, transaction_id) VALUES (?1, ?2)";
        self.run(sql, [holding_id, transaction_id]).map(drop)
    }

    /// The transaction that used a lot up, when one did.
    pub fn consumed_by(&self, holding_id: &str) -> Result<Option<String>> {
        let sql = "SELECT transaction_id FROM consumed WHERE holding_id = ?1";
        self.one(sql, [holding_id], |found| found.get(0))
    }

    /// The lots a transaction used up.
    pub fn consumed(&self, transaction_id: &str) -> Result<Vec<String>> {
        let sql = "SELECT holding_id FROM consumed WHERE transaction_id = ?1 ORDER BY holding_id";
        self.all(sql, [transaction_id], |found| found.get(0))
    }

    /// A list's current version and where in the sequence it was accepted.
    pub fn head(&self, list_id: &str) -> Result<Option<(String, u64)>> {
        let sql = "SELECT version_id, number FROM heads WHERE list_id = ?1";
        self.one(sql, [list_id], |found| {
            Ok((found.get(0)?, found.get::<_, i64>(1)?.cast_unsigned()))
        })
    }

    pub fn set_head(&self, list_id: &str, version_id: &str, number: u64) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO heads (list_id, version_id, number) VALUES (?1, ?2, ?3)";
        let values = params![list_id, version_id, number.cast_signed()];
        self.run(sql, values).map(drop)
    }

    /// Empty the tables that are derived from the rows, before they are worked out again.
    pub fn clear_derived(&self) -> Result<()> {
        for table in ["lot_entries", "consumed", "heads"] {
            self.run(&format!("DELETE FROM {table}"), [])?;
        }
        Ok(())
    }

    /// Keep something to tell the person, unless the same thing is already waiting.
    pub fn notify(&self, kind: &str, entity: &str, row_id: &str, detail: &str) -> Result<()> {
        let sql = "INSERT INTO notices (kind, entity, row_id, detail)
                   SELECT ?1, ?2, ?3, ?4 WHERE NOT EXISTS (
                       SELECT 1 FROM notices
                       WHERE kind = ?1 AND entity = ?2 AND row_id = ?3 AND detail = ?4)";
        self.run(sql, [kind, entity, row_id, detail]).map(drop)
    }

    /// Every notice, oldest first.
    pub fn notices(&self) -> Result<Vec<Notice>> {
        let sql = "SELECT id, kind, entity, row_id, detail FROM notices ORDER BY id";
        self.all(sql, [], |found| {
            Ok(Notice {
                id: found.get(0)?,
                kind: found.get(1)?,
                entity: found.get(2)?,
                row_id: found.get(3)?,
                detail: found.get(4)?,
            })
        })
    }

    pub fn dismiss(&self, id: u32) -> Result<()> {
        self.run("DELETE FROM notices WHERE id = ?1", [id])
            .map(drop)
    }

    /// Remove everything the database holds.
    pub fn wipe(&self) -> Result<()> {
        for table in NAMES {
            self.run(&format!("DELETE FROM {table}"), [])?;
        }
        Ok(())
    }
}
