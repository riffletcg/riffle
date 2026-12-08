//! What each fuzz target checks, apart from libFuzzer, so that `cargo test` replays the
//! committed corpus on a stable toolchain and the fuzzers check the same things.
//!
//! [`PARSERS`] lists every function of the core that reads what a person or another program
//! gives it, with the target that fuzzes it, and [`TARGETS`] the check each target runs. A
//! test holds the two lists, the targets in `Cargo.toml`, their files, and their corpora
//! equal (ADR 0051).

#![forbid(unsafe_code)]

use std::sync::LazyLock;

use riffle_core_api::{
    Answer, DeviceKeys, GameLog, Keyring, ListText, Operation, Pulled, Row, ScanMode, ScanSettings,
    Signals, SpaceKey, from_json, to_json,
};
use riffle_core_crypto as crypto;
use riffle_core_query::fields::GAMES;
use riffle_core_recognition::index::{Index, Layout};
use riffle_core_store::Store;
use riffle_core_sync as sync;

/// A check: what a target does with one input.
pub type Check = fn(&[u8]);

/// Every target, by name, with its check.
pub const TARGETS: [(&str, Check); 8] = [
    ("arena_log", arena_log),
    ("crypto_text", crypto_text),
    ("format_definition", format_definition),
    ("list_text", list_text),
    ("printed_text", printed_text),
    ("query", query),
    ("recognition_index", recognition_index),
    ("sync_payloads", sync_payloads),
];

/// Every parser of what a person or another program gives the core, by its path, with the
/// target that fuzzes it.
pub const PARSERS: [(&str, &str); 14] = [
    ("riffle_core_lists::parse", "list_text"),
    ("riffle_core_lists::resolve", "list_text"),
    ("riffle_core_query::parse", "query"),
    ("riffle_core_imports::mtg::arena::parse", "arena_log"),
    ("riffle_core_lists::format::read", "format_definition"),
    (
        "riffle_core_recognition::index::Layout::read",
        "recognition_index",
    ),
    ("riffle_core_recognition::read_printed", "printed_text"),
    ("riffle_core_crypto::decrypt_row", "crypto_text"),
    ("riffle_core_crypto::unwrap_space_key", "crypto_text"),
    ("riffle_core_crypto::unlock_by_prf", "crypto_text"),
    ("riffle_core_crypto::unlock_by_recovery", "crypto_text"),
    ("riffle_core_crypto::unlock_by_approval", "crypto_text"),
    ("riffle_core_sync::checkpoint", "sync_payloads"),
    ("riffle_core_sync::settle", "sync_payloads"),
];

/// The input as text, or nothing when it is not UTF-8.
fn text(data: &[u8]) -> &str {
    std::str::from_utf8(data).unwrap_or_default()
}

/// The game the first byte picks, and the text after it.
fn game_and_text(data: &[u8]) -> Option<(&'static str, &str)> {
    let (game, rest) = data.split_first()?;
    Some((GAMES[usize::from(*game) % GAMES.len()], text(rest)))
}

/// Read list text: the parser must answer, and what it read must survive its own JSON,
/// resolve against an empty release, and be checked against a format that judges nothing.
pub fn list_text(data: &[u8]) {
    if let Some((game, text)) = game_and_text(data) {
        let list = riffle_core_lists::parse(game, text);
        let again: ListText = from_json(&to_json(&list)).expect("a read list is valid JSON");
        assert_eq!(again, list);
        let resolved = riffle_core_lists::resolve(&list, &[], &[], None);
        assert_eq!(resolved.entries.len(), list.entries.len());
    }
}

/// Read search text: the parser must answer with an expression that can be evaluated, or
/// with errors that point inside the text.
pub fn query(data: &[u8]) {
    if let Some((game, text)) = game_and_text(data) {
        match riffle_core_query::parse(game, text) {
            Ok(query) => {
                let row = Row {
                    id: String::new(),
                    fields: Default::default(),
                };
                query.matches(&row);
            }
            Err(errors) => {
                let length = text.chars().count();
                assert!(!errors.is_empty());
                for error in errors {
                    assert!(error.span.start <= error.span.end);
                    assert!(error.span.end as usize <= length);
                }
            }
        }
    }
}

/// Read a Magic: The Gathering Arena log: the reader must answer, count no more unknown
/// messages than the log has lines, and give a result that survives its own JSON.
pub fn arena_log(data: &[u8]) {
    let log = riffle_core_imports::mtg::arena::parse(data);
    assert!(log.unknown <= log.lines);
    let again: GameLog = from_json(&to_json(&log)).expect("a read log is valid JSON");
    assert_eq!(again, log);
}

/// Read a format definition: reading must answer, and a list checked against a definition
/// is judged or shown as not checked, with a problem whenever it is not legal.
pub fn format_definition(data: &[u8]) {
    let document = text(data);
    let read = riffle_core_lists::format::read(document);
    let game = read
        .as_ref()
        .map_or("mtg", |prepared| prepared.format.game.as_str());
    let list = riffle_core_lists::parse(game, "4 Lightning Bolt\n1 Island");
    let resolved = riffle_core_lists::resolve(&list, &[], &[], None);
    let checked = riffle_core_lists::check(&resolved, document, &[], "paper", None);
    let legal = checked.verdict == riffle_core_api::Verdict::Legal;
    assert!(legal || !checked.problems.is_empty());
}

/// Read a recognition index: a file is refused or safe to scan, and every candidate a
/// scan lists has a likeness and a score from 0 to 1.
pub fn recognition_index(data: &[u8]) {
    if let Ok(layout) = Layout::read(data) {
        let index = Index::new(data, &layout);
        let fingerprint = vec![0x5a; index.width()];
        let settings = ScanSettings {
            mode: ScanMode::Ask,
            set_lock: Some("M3C".to_owned()),
            language_lock: None,
            candidates: 3,
        };
        let signals = Signals {
            code: Some("M3C".to_owned()),
            number: Some("283".to_owned()),
            language: Some("en".to_owned()),
        };
        let scan = riffle_core_recognition::decide(&index, &fingerprint, &signals, &settings);
        for candidate in &scan.candidates {
            assert!((0.0..=1.0).contains(&candidate.picture), "{candidate:?}");
            assert!((0.0..=1.0).contains(&candidate.score), "{candidate:?}");
        }
    }
}

/// Read the lines of a card's text for the game the first byte picks: the reader must
/// answer, and give each part it reads as it was printed, in capitals.
pub fn printed_text(data: &[u8]) {
    if let Some((game, text)) = game_and_text(data) {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let signals = riffle_core_recognition::read_printed(game, &lines);
        for part in [&signals.code, &signals.number].into_iter().flatten() {
            assert!(!part.is_empty());
            assert_eq!(part, &part.to_uppercase());
        }
    }
}

/// The keys the crypto and sync targets open with, made once.
struct Keys {
    space: SpaceKey,
    master: String,
    device: DeviceKeys,
}

static KEYS: LazyLock<Keys> = LazyLock::new(|| {
    let master = crypto::new_account("fuzz")
        .master_key
        .expect("a master key");
    Keys {
        space: crypto::new_space_key("space", &master)
            .key
            .expect("a space key"),
        master,
        device: crypto::new_device_keys(),
    }
});

/// Read text as each thing the core opens: no text the fuzzer makes opens, since that
/// would be a forgery, and each is refused with a problem.
pub fn crypto_text(data: &[u8]) {
    let text = text(data);
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let keys = &*KEYS;
    let secret = keys.device.secret_key.as_deref().unwrap_or_default();
    let opened = [
        crypto::decrypt_row(
            std::slice::from_ref(&keys.space),
            &keys.space.key_id,
            "space",
            "row",
            1,
            text,
        ),
        crypto::unwrap_space_key("space", &keys.space.key_id, &keys.master, text),
        crypto::unlock_by_prf("user", "key", first, rest, "credential"),
        crypto::unlock_by_recovery("user", "key", first, rest),
        crypto::unlock_by_approval("user", "request", text, secret),
    ];
    for opened in opened {
        assert!(opened.opened.is_none());
        assert!(!opened.problems.is_empty());
    }
}

/// A device in memory with a row of each kind it keeps, its changes on their way.
fn device() -> (Store, Keyring, Vec<String>) {
    let keyring = Keyring {
        current: KEYS.space.key_id.clone(),
        keys: vec![KEYS.space.clone()],
        readable: vec!["folders".to_owned()],
    };
    let mut store = Store::open(":memory:").expect("a database in memory");
    sync::begin(&mut store, "space");
    let operations = [
        ("folders", "create", r#"{"name":"Trades"}"#),
        ("decks", "create", r#"{"name":"Burn"}"#),
        (
            "ledger_transactions",
            "acquire",
            r#"{"date":"2026-12-01","entries":[{"holding_id":"lot","qty":2}],"holdings":[{"id":"lot"}]}"#,
        ),
        ("list_versions", "new_version", r#"{"list_id":"list"}"#),
    ];
    for (entity, operation, fields) in operations {
        let operation = Operation {
            entity: entity.to_owned(),
            row_id: None,
            operation: operation.to_owned(),
            fields: fields.to_owned(),
        };
        sync::apply(&mut store, &operation);
    }
    let sent = sync::outgoing(&mut store, &keyring, "1.0.0", 100).changes;
    let changes = sent.into_iter().map(|change| change.change_id).collect();
    (store, keyring, changes)
}

/// Take JSON as the service's checkpoint, when the first byte is even, or as its answers to
/// the changes on their way, each taken as an answer to one of them: the device must answer
/// with where it stands, and still give its rows and digests afterwards.
pub fn sync_payloads(data: &[u8]) {
    let Some((kind, json)) = data.split_first() else {
        return;
    };
    let (mut store, keyring, changes) = device();
    let progress = if kind % 2 == 0 {
        let Ok(pulled) = from_json::<Pulled>(text(json)) else {
            return;
        };
        sync::checkpoint(&mut store, &keyring, &pulled)
    } else {
        let Ok(mut answers) = from_json::<Vec<Answer>>(text(json)) else {
            return;
        };
        for (answer, change) in answers.iter_mut().zip(changes.iter().cycle()) {
            answer.change_id.clone_from(change);
        }
        sync::settle(&mut store, &keyring, &answers)
    };
    let again = sync::status(&mut store);
    assert_eq!(again.state, progress.state);
    for entity in [
        "folders",
        "decks",
        "holdings",
        "ledger_transactions",
        "list_versions",
    ] {
        sync::rows(&mut store, entity);
    }
    sync::digests(&mut store);
}
