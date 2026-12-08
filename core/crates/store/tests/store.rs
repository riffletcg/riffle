//! The local database: what is written is read back, work is all kept or all dropped, and
//! signing out leaves nothing.

use riffle_core_api::Code;
use riffle_core_store::{Row, Store};

fn lot(id: &str) -> Row {
    Row {
        entity: "holdings".to_owned(),
        id: id.to_owned(),
        version: 1,
        number: 7,
        record: r#"{"condition":"nm"}"#.to_owned(),
        base: Some(r#"{"condition":"nm"}"#.to_owned()),
        deleted: false,
    }
}

fn folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("riffle-store-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_row_written_to_a_file_is_read_back_when_the_file_is_opened_again() {
    let folder = folder("reopen");
    let path = folder.join("cache.db");
    let path = path.to_str().unwrap();
    let mut store = Store::open(path).unwrap();
    store
        .transaction(|tables| tables.put_row(&lot("a")))
        .unwrap();
    drop(store);

    let mut store = Store::open(path).unwrap();
    let found = store
        .transaction(|tables| tables.row("holdings", "a"))
        .unwrap();
    assert_eq!(found, Some(lot("a")));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn work_that_gives_a_problem_leaves_nothing_behind() {
    let mut store = Store::open(":memory:").unwrap();
    let failed = store.transaction(|tables| {
        tables.put_row(&lot("a"))?;
        tables.enqueue("change", "holdings", "a", "create", None, None)?;
        // A second change with the same identifier is refused by the table.
        tables.enqueue("change", "holdings", "a", "create", None, None)
    });
    assert_eq!(failed.unwrap_err().code, Code::StoreUnavailable.as_str());
    let (rows, queue) = store
        .transaction(|tables| Ok((tables.every_row()?, tables.queue()?)))
        .unwrap();
    assert!(rows.is_empty() && queue.is_empty());
}

#[test]
fn the_queue_keeps_its_order_and_what_each_change_was_sent_with() {
    let mut store = Store::open(":memory:").unwrap();
    let queue = store
        .transaction(|tables| {
            tables.enqueue("one", "holdings", "a", "create", None, None)?;
            tables.enqueue(
                "two",
                "ledger_transactions",
                "t",
                "acquire",
                Some("one"),
                None,
            )?;
            tables.enqueue("three", "holdings", "a", "set_fields", None, None)?;
            let first = tables.queue()?[0].position;
            tables.set_sent(first, Some("{}"), Some("key-1"))?;
            tables.dequeue(tables.queued("two")?.unwrap().position)?;
            tables.queue()
        })
        .unwrap();
    let seen: Vec<_> = queue
        .iter()
        .map(|change| {
            let sent = (change.sent.as_deref(), change.key_id.as_deref());
            (change.change_id.as_str(), sent)
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("one", (Some("{}"), Some("key-1"))),
            ("three", (None, None))
        ]
    );
}

#[test]
fn a_lots_quantity_is_the_sum_of_its_entries() {
    let mut store = Store::open(":memory:").unwrap();
    let (held, after) = store
        .transaction(|tables| {
            tables.put_entries("bought", &[("lot".to_owned(), 4), ("other".to_owned(), 1)])?;
            tables.put_entries("sold", &[("lot".to_owned(), -1)])?;
            let held = tables.quantity("lot")?;
            tables.remove_entries("sold")?;
            Ok((held, tables.quantity("lot")?))
        })
        .unwrap();
    assert_eq!((held, after), (3, 4));
}

#[test]
fn the_same_notice_is_kept_once_until_it_is_dismissed() {
    let mut store = Store::open(":memory:").unwrap();
    let notices = store
        .transaction(|tables| {
            tables.notify("gone", "holdings", "a", "{}")?;
            tables.notify("gone", "holdings", "a", "{}")?;
            tables.notify("gone", "holdings", "b", "{}")?;
            let first = tables.notices()?[0].id;
            tables.dismiss(first)?;
            tables.notices()
        })
        .unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].row_id, "b");
}

/// Whether any file in a folder holds a text among its raw bytes.
fn left_behind(folder: &std::path::Path, text: &str) -> bool {
    std::fs::read_dir(folder).unwrap().any(|entry| {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        bytes
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    })
}

#[test]
fn emptying_the_database_leaves_none_of_a_persons_values_in_its_file() {
    let folder = folder("empty");
    let path = folder.join("cache.db");
    let path = path.to_str().unwrap();
    let mut store = Store::open(path).unwrap();
    let mut held = lot("kept-lot");
    held.record = r#"{"note":"a note only the person wrote"}"#.to_owned();
    store
        .transaction(|tables| {
            tables.set_meta("space", "the-persons-space")?;
            tables.put_row(&held)?;
            tables.enqueue("the-change", "holdings", "kept-lot", "create", None, None)?;
            tables.notify(
                "gone",
                "holdings",
                "kept-lot",
                "a note only the person wrote",
            )
        })
        .unwrap();
    let values = [
        "the-persons-space",
        "kept-lot",
        "the-change",
        "a note only the person wrote",
    ];
    assert!(values.iter().all(|value| left_behind(&folder, value)));

    store.transaction(|tables| tables.wipe()).unwrap();
    drop(store);
    let found: Vec<_> = values
        .into_iter()
        .filter(|value| left_behind(&folder, value))
        .collect();
    assert_eq!(found, Vec::<&str>::new());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn signing_out_removes_the_file_and_everything_in_it() {
    let folder = folder("destroy");
    let path = folder.join("cache.db");
    let path = path.to_str().unwrap();
    let mut store = Store::open(path).unwrap();
    store
        .transaction(|tables| tables.put_row(&lot("a")))
        .unwrap();
    drop(store);

    Store::destroy(path).unwrap();
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    let mut store = Store::open(path).unwrap();
    let rows = store.transaction(|tables| tables.every_row()).unwrap();
    assert!(rows.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_database_from_a_newer_core_asks_for_an_update() {
    let folder = folder("newer");
    let path = folder.join("cache.db");
    let path = path.to_str().unwrap();
    drop(Store::open(path).unwrap());
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .execute_batch("PRAGMA user_version = 99")
        .unwrap();
    drop(connection);

    let problem = Store::open(path)
        .err()
        .expect("a newer database is refused");
    assert_eq!(problem.code, Code::UpdateRequired.as_str());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn opening_only_a_database_that_exists_refuses_a_wrong_path_and_makes_nothing() {
    let folder = folder("existing");
    let path = folder.join("cache.db");
    let path = path.to_str().unwrap();
    let problem = Store::open_existing(path)
        .err()
        .expect("a missing database is refused");
    assert_eq!(problem.code, Code::StoreUnavailable.as_str());
    assert!(!folder.join("cache.db").exists());

    drop(Store::open(path).unwrap());
    assert!(Store::open_existing(path).is_ok());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_database_of_the_first_version_gains_the_keys_and_keeps_its_rows() {
    let folder = folder("first");
    let path = folder.join("cache.db");
    let path = path.to_str().unwrap();
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE rows (entity TEXT NOT NULL, id TEXT NOT NULL, version INTEGER NOT NULL,
                 number INTEGER NOT NULL, record TEXT NOT NULL, base TEXT,
                 deleted INTEGER NOT NULL, PRIMARY KEY (entity, id)) STRICT, WITHOUT ROWID;
             CREATE TABLE queue (position INTEGER PRIMARY KEY AUTOINCREMENT,
                 change_id TEXT NOT NULL UNIQUE, entity TEXT NOT NULL, row_id TEXT NOT NULL,
                 operation TEXT NOT NULL, needs TEXT, sent TEXT) STRICT;
             INSERT INTO rows VALUES ('holdings', 'a', 1, 7, '{\"condition\":\"nm\"}',
                 '{\"condition\":\"nm\"}', 0);
             INSERT INTO queue (change_id, entity, row_id, operation) VALUES ('c', 'holdings', 'a', 'set_fields');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    drop(connection);

    let mut store = Store::open_existing(path).unwrap();
    let (row, queued) = store
        .transaction(|tables| {
            tables.set_row_key("holdings", "a", Some("key-1"))?;
            Ok((tables.row("holdings", "a")?, tables.queue()?))
        })
        .unwrap();
    assert_eq!(row, Some(lot("a")));
    assert_eq!(queued[0].key_id, None);
    let key = store
        .transaction(|tables| tables.row_key("holdings", "a"))
        .unwrap();
    assert_eq!(key.as_deref(), Some("key-1"));
    std::fs::remove_dir_all(folder).unwrap();
}
