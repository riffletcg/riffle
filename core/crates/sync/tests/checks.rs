//! The device half step by step: what it refuses, what it keeps, and what it never shows
//! the service.

use riffle_core_api::{AcceptedChange, Code, Keyring, PullKind, Pulled, SyncState};
use riffle_core_sync::cases::{Client, assert_converged, new_space};
use riffle_core_sync::standin::{Memory, Recording, Service};
use riffle_core_sync::{
    PROTOCOL, begin, checkpoint, digest, outgoing, settle, status, verify, with_existing,
};
use serde_json::{Value, json};

const HOLDINGS: &str = "holdings";
const LEDGER: &str = "ledger_transactions";
const LISTS: &str = "list_versions";

fn code(problems: &[riffle_core_api::Problem]) -> &str {
    problems.first().map_or("", |problem| problem.code.as_str())
}

fn alone() -> (Memory, Client) {
    let (space, keyring) = new_space();
    (Memory::default(), Client::new(&space, &keyring))
}

fn together() -> (Memory, Client, Client) {
    let (space, keyring) = new_space();
    (
        Memory::default(),
        Client::new(&space, &keyring),
        Client::new(&space, &keyring),
    )
}

#[test]
fn what_a_device_cannot_do_is_refused_before_it_is_queued() {
    let (_, mut device) = alone();
    let lot = device.acquire("sol-ring-m3c-283", 2);
    let queued = status(&mut device.store).queued;
    let entry = |quantity: i64| json!({"date": "2026-12-01", "entries": [{"holding_id": lot, "qty": quantity}]});
    let refused = [
        (
            device.try_apply(HOLDINGS, None, "polish", json!({})),
            Code::SyncUnknownOperation,
        ),
        (
            device.try_apply(LEDGER, None, "create", entry(1)),
            Code::SyncUnknownOperation,
        ),
        (
            device.try_apply(LEDGER, None, "acquire", json!({"entries": "two"})),
            Code::SyncInvalidFields,
        ),
        (
            device.try_apply(LEDGER, None, "dispose", entry(-3)),
            Code::SyncNotEnough,
        ),
        (
            device.try_apply(LISTS, None, "new_version", json!({"note": "no list"})),
            Code::SyncInvalidFields,
        ),
        (
            device.try_apply("folders", Some("none"), "set_fields", json!({"name": "x"})),
            Code::SyncRowMissing,
        ),
        (
            device.try_apply("folders", Some("none"), "delete", json!({})),
            Code::SyncRowMissing,
        ),
        (
            device.try_apply(HOLDINGS, Some(&lot), "create", json!({})),
            Code::SyncRowExists,
        ),
        (
            device.try_apply(HOLDINGS, Some(&lot), "delete", json!({})),
            Code::SyncLotHoldsCopies,
        ),
    ];
    for (applied, expected) in refused {
        assert_eq!(code(&applied.problems), expected.as_str());
    }
    assert_eq!(
        status(&mut device.store).queued,
        queued,
        "nothing refused was queued"
    );
    assert_eq!(device.quantity(&lot), 2);
}

#[test]
fn a_database_holds_one_space() {
    let (_, mut device) = alone();
    let again = begin(&mut device.store, &device.space.clone());
    assert!(again.problems.is_empty());
    let other = begin(&mut device.store, "another-space");
    assert_eq!(code(&other.problems), Code::StoreWrongSpace.as_str());
}

#[test]
fn a_row_made_and_deleted_before_it_was_sent_never_reaches_the_service() {
    let (mut service, mut device) = alone();
    let folder = device.apply("folders", None, "create", json!({"name": "Mistake"}));
    device.apply(
        "folders",
        Some(&folder),
        "set_fields",
        json!({"name": "Still a mistake"}),
    );
    device.apply("folders", Some(&folder), "delete", json!({}));
    assert_eq!(status(&mut device.store).queued, 0);
    device.sync(&mut service);
    assert!(service.held().is_empty());
}

#[test]
fn edits_to_one_row_wait_as_one_change_and_an_edit_made_while_it_is_sent_follows_it() {
    let (mut service, mut device) = alone();
    let folder = device.apply("folders", None, "create", json!({"name": "A"}));
    device.apply("folders", Some(&folder), "set_fields", json!({"name": "B"}));
    device.apply("folders", Some(&folder), "move", json!({"parent": "root"}));
    assert_eq!(status(&mut device.store).queued, 1);

    let sent = outgoing(&mut device.store, &device.keyring, "1.0.0", 100).changes;
    assert_eq!(
        (sent.len(), sent[0].operation.as_str(), sent[0].base_version),
        (1, "create", Some(0))
    );
    device.apply("folders", Some(&folder), "set_fields", json!({"name": "C"}));
    assert_eq!(status(&mut device.store).queued, 2);
    let again = outgoing(&mut device.store, &device.keyring, "1.0.0", 100).changes;
    assert_eq!(
        again.len(),
        1,
        "the later edit waits for the answer to the first"
    );
    assert_eq!(again[0].change_id, sent[0].change_id);

    let answers = service.push(&sent);
    assert_eq!(
        service.push(&again),
        answers,
        "a change sent twice is answered as it was"
    );
    settle(&mut device.store, &device.keyring, &answers);
    let next = outgoing(&mut device.store, &device.keyring, "1.0.0", 100).changes;
    assert_eq!(
        (next[0].operation.as_str(), next[0].base_version),
        ("set_fields", Some(1))
    );
    settle(&mut device.store, &device.keyring, &service.push(&next));

    let mut other = Client::join(&device.space.clone(), &device.keyring.clone(), &mut service);
    assert_eq!(
        other.fields("folders", &folder),
        Some(json!({"name": "C", "parent": "root"}))
    );
    assert_eq!(other.rows("folders")[0].version, 2);
}

#[test]
fn a_checkpoint_waits_while_a_change_is_on_its_way() {
    let (mut service, mut device, mut other) = together();
    other.apply("folders", None, "create", json!({"name": "Theirs"}));
    other.sync(&mut service);
    device.apply("folders", None, "create", json!({"name": "Mine"}));
    let sent = outgoing(&mut device.store, &device.keyring, "1.0.0", 100).changes;

    let early = device.receive(&mut service);
    assert_eq!(code(&early.problems), Code::SyncQueueNotEmpty.as_str());
    assert_eq!((early.applied, device.rows("folders").len()), (0, 1));

    settle(&mut device.store, &device.keyring, &service.push(&sent));
    let after = device.receive(&mut service);
    assert!(after.problems.is_empty());
    assert_eq!((after.applied, device.rows("folders").len()), (2, 2));
}

#[test]
fn what_another_device_did_is_merged_with_edits_still_waiting_here() {
    let (mut service, mut here, mut there) = together();
    let lot = here.acquire("sol-ring-m3c-283", 1);
    let folder = here.apply("folders", None, "create", json!({"name": "Bulk"}));
    assert_converged(&mut here, &mut there, &mut service);

    here.apply(HOLDINGS, Some(&lot), "set_fields", json!({"note": "mine"}));
    here.apply(
        "folders",
        Some(&folder),
        "set_fields",
        json!({"name": "Bulk rares"}),
    );
    there.apply(
        HOLDINGS,
        Some(&lot),
        "set_fields",
        json!({"condition": "lp"}),
    );
    there.apply("folders", Some(&folder), "delete", json!({}));
    there.sync(&mut service);

    // This device hears of the other's changes before it has sent its own.
    let received = here.receive(&mut service);
    assert!(received.problems.is_empty(), "{:?}", received.problems);
    let merged = here.fields(HOLDINGS, &lot).unwrap();
    assert_eq!(
        (&merged["note"], &merged["condition"]),
        (&json!("mine"), &json!("lp"))
    );
    assert_eq!(here.fields("folders", &folder), None);
    assert_eq!(
        here.noticed("gone"),
        [(folder, json!({"mine": {"name": "Bulk rares"}}))]
    );
    assert_eq!(
        received.queued, 1,
        "the edit to the lot still waits, on the new version"
    );

    assert_converged(&mut here, &mut there, &mut service);
    assert_eq!(there.fields(HOLDINGS, &lot).unwrap()["note"], "mine");
}

#[test]
fn a_whole_download_keeps_and_replays_what_was_waiting() {
    let (mut service, mut here, mut there) = together();
    let lot = here.acquire("sol-ring-m3c-283", 2);
    let edited = here.apply("folders", None, "create", json!({"name": "Decks"}));
    let removed = here.apply("folders", None, "create", json!({"name": "Sold"}));
    assert_converged(&mut here, &mut there, &mut service);

    here.apply(
        "folders",
        Some(&edited),
        "set_fields",
        json!({"colour": "blue"}),
    );
    here.apply(
        "folders",
        Some(&removed),
        "set_fields",
        json!({"name": "Sold, mostly"}),
    );
    let made = here.apply("folders", None, "create", json!({"name": "New"}));
    here.apply(
        LEDGER,
        None,
        "dispose",
        json!({"date": "2026-12-01", "entries": [{"holding_id": lot, "qty": -1}]}),
    );
    there.apply(
        "folders",
        Some(&edited),
        "set_fields",
        json!({"name": "Decks, built"}),
    );
    there.apply("folders", Some(&removed), "delete", json!({}));
    there.sync(&mut service);

    let space = here.space.clone();
    let downloaded = checkpoint(&mut here.store, &here.keyring, &service.snapshot(&space));
    assert!(downloaded.problems.is_empty(), "{:?}", downloaded.problems);
    assert_eq!(
        here.fields("folders", &edited),
        Some(json!({"name": "Decks, built", "colour": "blue"}))
    );
    assert_eq!(here.fields("folders", &removed), None);
    assert_eq!(here.noticed("gone").len(), 1);
    assert_eq!(here.fields("folders", &made), Some(json!({"name": "New"})));
    assert_eq!(
        here.quantity(&lot),
        1,
        "the sale made here is still counted"
    );
    assert_eq!(
        downloaded.queued, 3,
        "the edit, the new folder, and the sale still wait"
    );

    assert_converged(&mut here, &mut there, &mut service);
    assert_eq!(there.quantity(&lot), 1);
    assert_eq!(
        there.fields("folders", &edited),
        Some(json!({"name": "Decks, built", "colour": "blue"}))
    );
}

#[test]
fn a_corrupted_local_row_is_found_and_put_right_without_losing_the_queue() {
    let (mut service, mut device, mut other) = together();
    let lot = device.acquire("black-lotus-lea-232", 1);
    let kept = device.apply("folders", None, "create", json!({"name": "Kept"}));
    let lost = device.apply("folders", None, "create", json!({"name": "Lost"}));
    assert_converged(&mut device, &mut other, &mut service);
    device.apply(
        "folders",
        Some(&kept),
        "set_fields",
        json!({"name": "Kept, renamed"}),
    );
    let unsent = device.apply("folders", None, "create", json!({"name": "Not sent yet"}));

    // Damage the database behind the device's back: one row at a version the service
    // never gave, and one row gone.
    device
        .store
        .transaction(|tables| {
            let mut row = tables.row(HOLDINGS, &lot)?.expect("the lot");
            row.version = 7;
            tables.put_row(&row)?;
            tables.remove_row("folders", &lost)
        })
        .unwrap();

    let space = device.space.clone();
    let applied = status(&mut device.store).applied;
    let theirs = service
        .digests(&space, applied)
        .expect("the space is still");
    let found = verify(&mut device.store, &theirs);
    assert!(!found.matches);
    let document: Vec<Value> =
        serde_json::from_str(&found.unsent.expect("the queue to keep")).unwrap();
    let waiting: Vec<_> = document
        .iter()
        .map(|change| (&change["operation"], &change["record"]["name"]))
        .collect();
    assert_eq!(
        waiting,
        [
            (&json!("set_fields"), &json!("Kept, renamed")),
            (&json!("create"), &json!("Not sent yet"))
        ]
    );
    assert_eq!(status(&mut device.store).state, SyncState::Download);
    assert_eq!(device.noticed("resynced").len(), 1);

    device.sync(&mut service);
    let notice = device.notices()[0].id;
    riffle_core_sync::dismiss(&mut device.store, notice);
    assert_eq!(device.rows(HOLDINGS)[0].version, 1);
    assert_eq!(device.fields("folders", &lost).unwrap()["name"], "Lost");
    assert_converged(&mut device, &mut other, &mut service);
    assert_eq!(
        other.fields("folders", &kept).unwrap()["name"],
        "Kept, renamed"
    );
    assert_eq!(
        other.fields("folders", &unsent).unwrap()["name"],
        "Not sent yet"
    );
}

#[test]
fn nothing_private_is_readable_in_what_the_service_holds_or_in_the_traffic() {
    let (space, keyring) = new_space();
    let mut service = Recording::new(Memory::default());
    let mut one = Client::new(&space, &keyring);
    let mut other = Client::new(&space, &keyring);
    let lot = one.acquire("PRIVATE-PRODUCT", 3);
    one.apply(
        HOLDINGS,
        Some(&lot),
        "set_fields",
        json!({"note": "PRIVATE-NOTE", "location": "PRIVATE-PLACE"}),
    );
    let folder = one.apply("folders", None, "create", json!({"name": "PRIVATE-FOLDER"}));
    one.apply(
        LISTS,
        None,
        "new_version",
        json!({"list_id": "PRIVATE-LIST", "body": "PRIVATE-BODY"}),
    );
    assert_converged(&mut one, &mut other, &mut service);
    // A stale change and its merge cross too.
    one.apply(
        "folders",
        Some(&folder),
        "set_fields",
        json!({"name": "PRIVATE-RENAMED"}),
    );
    other.apply(
        "folders",
        Some(&folder),
        "set_fields",
        json!({"name": "PRIVATE-OTHER"}),
    );
    assert_converged(&mut one, &mut other, &mut service);
    assert_eq!(
        other.noticed("field_conflict").len() + one.noticed("field_conflict").len(),
        1
    );

    let held = service.service.held();
    let seen: Vec<&String> = service.traffic.iter().chain(&held).collect();
    assert!(seen.len() > 20, "the traffic and the stored rows were read");
    for line in &seen {
        assert!(
            !line.contains("PRIVATE"),
            "a private field is readable in {line}"
        );
        assert!(
            !line.contains("\"qty\"") && !line.contains("product_id"),
            "a field's name is readable in {line}"
        );
    }
    // What does cross in the clear: which row, of which kind, at which version.
    assert!(
        seen.iter()
            .any(|line| line.contains(&lot) && line.contains("\"entity\":\"holdings\""))
    );
}

#[test]
fn only_rows_their_owner_made_readable_cross_in_the_clear() {
    let (space, mut keyring) = new_space();
    keyring.readable = vec!["marks".to_owned()];
    let mut service = Recording::new(Memory::default());
    let mut one = Client::new(&space, &keyring);
    let mut other = Client::new(&space, &keyring);
    let mark = one.apply(
        "marks",
        None,
        "create",
        json!({"product_id": "sol-ring-m3c-283", "alert_below": "1.50"}),
    );
    one.apply("folders", None, "create", json!({"name": "PRIVATE-FOLDER"}));
    assert_converged(&mut one, &mut other, &mut service);
    assert_eq!(other.fields("marks", &mark).unwrap()["alert_below"], "1.50");
    assert!(
        service
            .traffic
            .iter()
            .any(|line| line.contains("alert_below"))
    );
    assert!(!service.traffic.iter().any(|line| line.contains("PRIVATE")));

    // A row of a private kind that arrives in the clear did not come from this account's
    // devices, and is not taken.
    let forged = Pulled {
        kind: PullKind::Changes,
        number: 99,
        changes: vec![AcceptedChange {
            number: 99,
            entity: "folders".to_owned(),
            row_id: "forged".to_owned(),
            version: 1,
            operation: "create".to_owned(),
            key_id: None,
            payload: Some(r#"{"name":"Forged"}"#.to_owned()),
            protocol_version: PROTOCOL,
        }],
    };
    let refused = checkpoint(&mut other.store, &keyring, &forged);
    assert_eq!(code(&refused.problems), Code::SyncUnreadable.as_str());
    assert_eq!(other.fields("folders", "forged"), None);
}

#[test]
fn a_checkpoint_is_applied_whole_or_not_at_all() {
    let (mut service, mut one, mut other) = together();
    one.apply("folders", Some("first"), "create", json!({"name": "First"}));
    one.apply(
        "folders",
        Some("second"),
        "create",
        json!({"name": "Second"}),
    );
    one.sync(&mut service);
    let space = one.space.clone();
    let mut pulled = service.pull(&space, 0);
    assert_eq!(pulled.changes.len(), 2);

    // The second change is from a protocol this core does not speak.
    pulled.changes[1].protocol_version = PROTOCOL + 1;
    let newer = checkpoint(&mut other.store, &other.keyring, &pulled);
    assert_eq!(code(&newer.problems), Code::UpdateRequired.as_str());
    assert_eq!((newer.applied, other.rows("folders").len()), (0, 0));

    // The device lacks the key the rows were written under.
    let keyless = Keyring {
        keys: Vec::new(),
        ..other.keyring.clone()
    };
    let unread = checkpoint(&mut other.store, &keyless, &service.pull(&space, 0));
    assert_eq!(code(&unread.problems), Code::CryptoKeyUnknown.as_str());
    assert_eq!((unread.applied, other.rows("folders").len()), (0, 0));

    let whole = checkpoint(&mut other.store, &other.keyring, &service.pull(&space, 0));
    assert!(whole.problems.is_empty());
    assert_eq!((whole.applied, other.rows("folders").len()), (2, 2));
}

#[test]
fn two_saves_of_one_list_made_apart_are_both_kept_and_both_devices_say_so() {
    let (mut service, mut one, mut other) = together();
    let first = one.apply(
        LISTS,
        None,
        "new_version",
        json!({"list_id": "deck", "body": "v1"}),
    );
    assert_converged(&mut one, &mut other, &mut service);

    let save = |body: &str| json!({"list_id": "deck", "parent_version": first, "body": body});
    let earlier = one.apply(LISTS, None, "new_version", save("from one"));
    let later = other.apply(LISTS, None, "new_version", save("from the other"));
    let current = |client: &mut Client| -> Vec<String> {
        let versions = client.rows(LISTS).into_iter();
        versions
            .filter(|version| version.current == Some(true))
            .map(|version| version.id)
            .collect()
    };
    assert_eq!(
        current(&mut one),
        std::slice::from_ref(&earlier),
        "a device shows its own save at once"
    );
    one.sync(&mut service);
    other.sync(&mut service);
    assert_converged(&mut one, &mut other, &mut service);

    for client in [&mut one, &mut other] {
        assert_eq!(client.rows(LISTS).len(), 3, "every version is kept");
        assert_eq!(current(client), std::slice::from_ref(&later));
        let displaced = json!({"list_id": "deck", "by": later});
        assert_eq!(client.noticed("superseded"), [(earlier.clone(), displaced)]);
    }

    // A save made on the current version displaces nothing.
    one.apply(
        LISTS,
        None,
        "new_version",
        json!({"list_id": "deck", "parent_version": later, "body": "v3"}),
    );
    assert_converged(&mut one, &mut other, &mut service);
    assert_eq!(other.noticed("superseded").len(), 1);
}

#[test]
fn a_lot_two_devices_both_emptied_says_it_holds_less_than_nothing() {
    let (mut service, mut one, mut other) = together();
    let lot = one.acquire("sol-ring-m3c-283", 1);
    assert_converged(&mut one, &mut other, &mut service);
    let sale = json!({"date": "2026-12-01", "entries": [{"holding_id": lot, "qty": -1}]});
    one.apply(LEDGER, None, "dispose", sale.clone());
    other.apply(LEDGER, None, "dispose", sale);
    assert_converged(&mut one, &mut other, &mut service);
    for client in [&mut one, &mut other] {
        assert_eq!(
            client.quantity(&lot),
            -1,
            "both sales stand, as appended rows do"
        );
        assert_eq!(
            client.noticed("negative_quantity"),
            [(lot.clone(), json!({"quantity": -1}))]
        );
    }
}

#[test]
fn copies_put_in_a_lot_stay_counted_when_the_transaction_that_opened_it_is_refused() {
    let (mut service, mut one, mut other) = together();
    let lot = one.acquire("sol-ring-m3c-283", 2);
    let second = one.acquire("sol-ring-m3c-283", 1);
    assert_converged(&mut one, &mut other, &mut service);

    let entry = |lot: &str, quantity: i64| json!({"holding_id": lot, "qty": quantity});
    let new = |id: &str| json!({"id": id, "product_id": "sol-ring-m3c-283"});
    one.apply(LEDGER, None, "split", json!({"date": "2026-12-01", "entries": [entry(&lot, -2), entry("half", 1), entry("other-half", 1)], "holdings": [new("half"), new("other-half")]}));
    other.apply(LEDGER, None, "merge", json!({"date": "2026-12-01", "entries": [entry(&lot, -2), entry(&second, -1), entry("joined", 3)], "holdings": [new("joined")]}));
    other.apply(
        LEDGER,
        None,
        "acquire",
        json!({"date": "2026-12-01", "entries": [entry("joined", 4)]}),
    );
    one.sync(&mut service);
    assert_converged(&mut one, &mut other, &mut service);

    for client in [&mut one, &mut other] {
        assert_eq!(
            client.quantity("joined"),
            4,
            "the merge was refused, and the four copies bought after it stay"
        );
        assert_eq!(client.copies(), 3 + 4);
    }
}

#[test]
fn a_digest_is_the_same_whatever_order_its_rows_come_in() {
    let rows = [("b-row", 1), ("a-row", 2), ("é-row", 1), ("Z-row", 3)];
    let mut ordered = rows;
    ordered.sort_by(|one, other| one.0.as_bytes().cmp(other.0.as_bytes()));
    assert_eq!(digest("folders", rows), digest("folders", ordered));
    assert_eq!(digest("folders", rows).count, 4);
}

#[test]
fn a_step_on_a_path_with_no_database_is_refused_and_makes_none() {
    let path = std::env::temp_dir().join(format!("riffle-sync-missing-{}.db", std::process::id()));
    let refused = with_existing(path.to_str().unwrap(), status);
    assert_eq!(code(&refused.problems), Code::StoreUnavailable.as_str());
    assert!(!path.exists());
}
