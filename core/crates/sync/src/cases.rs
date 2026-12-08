//! The cases the two halves of sync must pass together.
//!
//! Each case is a function over any [`Service`]. The device half's tests run them against
//! the stand-in, and the service's tests run the same functions against the service. A
//! case takes a service nothing else is using, and fails by panicking, as a test does.
//!
//! [`Client`] is a device as a host would drive it: a local database, the space's keys,
//! and the rounds with the service.

use std::collections::BTreeMap;

use riffle_core_api::{Applied, Keyring, Notice, Operation, Progress, Record, SyncState};
use riffle_core_crypto::{new_account, new_id, new_space_key};
use riffle_core_store::Store;
use serde_json::{Value, json};

use crate::kinds::{HOLDINGS, LEDGER, LIST_VERSIONS};
use crate::standin::Service;

/// One device: its local database, its keys, and the version of the app on it.
pub struct Client {
    /// The device's local database.
    pub store: Store,
    /// The space's keys as the device holds them.
    pub keyring: Keyring,
    /// The version of the app, which the service may refuse as too old.
    pub version: String,
    /// The space the device syncs.
    pub space: String,
}

/// Every row of every entity as a device shows it, by entity: the row, its version, its
/// contents, a lot's quantity, and whether a list stands at the version.
pub type Shown = BTreeMap<String, Vec<(String, u32, Value, Option<i64>, Option<bool>)>>;

/// A new space and the keys of the account that owns it.
pub fn new_space() -> (String, Keyring) {
    let space = new_id().expect("randomness");
    let account = new_account("case-user");
    let master = account.master_key.expect("a master key");
    let key = new_space_key(&space, &master).key.expect("a space key");
    let keyring = Keyring {
        current: key.key_id.clone(),
        keys: vec![key],
        readable: Vec::new(),
    };
    (space, keyring)
}

impl Client {
    /// A device with an empty local database for a space.
    pub fn new(space: &str, keyring: &Keyring) -> Self {
        let mut store = Store::open(":memory:").expect("a database in memory");
        let begun = crate::begin(&mut store, space);
        assert!(begun.problems.is_empty(), "{:?}", begun.problems);
        Self {
            store,
            keyring: keyring.clone(),
            version: "1.0.0".to_owned(),
            space: space.to_owned(),
        }
    }

    /// A new device for an account that already has data: it downloads the whole space.
    pub fn join(space: &str, keyring: &Keyring, service: &mut impl Service) -> Self {
        let mut client = Self::new(space, keyring);
        let downloaded = crate::checkpoint(&mut client.store, keyring, &service.snapshot(space));
        assert!(downloaded.problems.is_empty(), "{:?}", downloaded.problems);
        client
    }

    /// Do something on the device, which may refuse it.
    pub fn try_apply(
        &mut self,
        entity: &str,
        row_id: Option<&str>,
        operation: &str,
        fields: Value,
    ) -> Applied {
        let operation = Operation {
            entity: entity.to_owned(),
            row_id: row_id.map(str::to_owned),
            operation: operation.to_owned(),
            fields: fields.to_string(),
        };
        crate::apply(&mut self.store, &operation)
    }

    /// Do something on the device, and give the row it made or changed.
    pub fn apply(
        &mut self,
        entity: &str,
        row_id: Option<&str>,
        operation: &str,
        fields: Value,
    ) -> String {
        let applied = self.try_apply(entity, row_id, operation, fields);
        assert!(applied.problems.is_empty(), "{:?}", applied.problems);
        applied.row_id.expect("the row that was changed")
    }

    /// Put copies into a new lot, as scanning a card does.
    pub fn acquire(&mut self, product: &str, quantity: i64) -> String {
        let lot = new_id().expect("randomness");
        let fields = json!({
            "date": "2026-12-01",
            "entries": [{"holding_id": lot, "qty": quantity}],
            "holdings": [{"id": lot, "product_id": product, "condition": "nm"}],
        });
        self.apply(LEDGER, None, "acquire", fields);
        lot
    }

    /// Run rounds with the service until nothing is left to send or the device must stop.
    pub fn sync(&mut self, service: &mut impl Service) -> Progress {
        let mut progress = crate::status(&mut self.store);
        for _ in 0..12 {
            let outgoing = crate::outgoing(&mut self.store, &self.keyring, &self.version, 100);
            assert!(outgoing.problems.is_empty(), "{:?}", outgoing.problems);
            if !outgoing.changes.is_empty() {
                let answers = service.push(&outgoing.changes);
                progress = crate::settle(&mut self.store, &self.keyring, &answers);
                assert!(progress.problems.is_empty(), "{:?}", progress.problems);
            }
            if progress.state == SyncState::Erased {
                return progress;
            }
            let pulled = if progress.state == SyncState::Download {
                service.snapshot(&self.space)
            } else {
                service.pull(&self.space, progress.applied)
            };
            progress = crate::checkpoint(&mut self.store, &self.keyring, &pulled);
            assert!(progress.problems.is_empty(), "{:?}", progress.problems);
            if let Some(theirs) = service.digests(&self.space, progress.applied)
                && progress.state != SyncState::Download
            {
                crate::verify(&mut self.store, &theirs);
                progress = crate::status(&mut self.store);
            }
            let stopped = matches!(
                progress.state,
                SyncState::Erased | SyncState::UpdateRequired
            );
            if stopped || progress.state == SyncState::Idle {
                return progress;
            }
        }
        panic!("sync did not settle: {progress:?}");
    }

    /// Take what the service holds without sending anything, as a device does when it is
    /// told the space has moved.
    pub fn receive(&mut self, service: &mut impl Service) -> Progress {
        let applied = crate::status(&mut self.store).applied;
        let pulled = service.pull(&self.space, applied);
        crate::checkpoint(&mut self.store, &self.keyring, &pulled)
    }

    /// The rows of an entity as the device shows them.
    pub fn rows(&mut self, entity: &str) -> Vec<Record> {
        let rows = crate::rows(&mut self.store, entity);
        assert!(rows.problems.is_empty(), "{:?}", rows.problems);
        rows.rows
    }

    /// One row's contents, when the device shows the row.
    pub fn fields(&mut self, entity: &str, id: &str) -> Option<Value> {
        let row = self.rows(entity).into_iter().find(|row| row.id == id)?;
        serde_json::from_str(&row.record).ok()
    }

    /// How many copies a lot holds.
    pub fn quantity(&mut self, holding: &str) -> i64 {
        let lot = self
            .rows(HOLDINGS)
            .into_iter()
            .find(|row| row.id == holding);
        lot.and_then(|lot| lot.quantity).unwrap_or(0)
    }

    /// The copies in every lot together.
    pub fn copies(&mut self) -> i64 {
        self.rows(HOLDINGS)
            .iter()
            .filter_map(|lot| lot.quantity)
            .sum()
    }

    /// Everything sync did that the person should see.
    pub fn notices(&mut self) -> Vec<Notice> {
        crate::waiting_notices(&mut self.store).notices
    }

    /// The notices of one kind, each as the row it is about and its detail.
    pub fn noticed(&mut self, kind: &str) -> Vec<(String, Value)> {
        let of_kind = self
            .notices()
            .into_iter()
            .filter(|notice| notice.kind == kind);
        let shown = |notice: Notice| {
            (
                notice.row_id,
                serde_json::from_str(&notice.detail).unwrap_or_default(),
            )
        };
        of_kind.map(shown).collect()
    }

    /// Everything the device shows.
    pub fn shown(&mut self) -> Shown {
        let entities = crate::digests(&mut self.store).entities;
        let mut shown = Shown::new();
        for entity in entities.into_iter().map(|digest| digest.entity) {
            let row = |row: Record| {
                let contents = serde_json::from_str(&row.record).unwrap_or_default();
                (row.id, row.version, contents, row.quantity, row.current)
            };
            let rows = self.rows(&entity).into_iter().map(row).collect();
            shown.insert(entity, rows);
        }
        shown
    }
}

/// Sync two devices until neither has anything to send, and check that they show the same
/// rows and agree with the service about which rows exist at which version.
pub fn assert_converged(one: &mut Client, other: &mut Client, service: &mut impl Service) {
    for _ in 0..2 {
        one.sync(service);
        other.sync(service);
    }
    for client in [&mut *one, &mut *other] {
        let progress = crate::status(&mut client.store);
        assert_eq!((progress.state, progress.queued), (SyncState::Idle, 0));
        let theirs = service
            .digests(&client.space, progress.applied)
            .expect("the space is still");
        let verified = crate::verify(&mut client.store, &theirs);
        assert!(
            verified.matches,
            "a device and the service hold different rows"
        );
        // The rounds themselves must agree with the service. A device that had to download
        // the space again to agree did something wrong on the way.
        let downloads = client.noticed("resynced");
        assert!(downloads.is_empty(), "a device had to download again");
    }
    assert_eq!(
        one.shown(),
        other.shown(),
        "the two devices show different rows"
    );
}

/// Two devices of one account, both up to date with an empty space.
fn pair(service: &mut impl Service) -> (Client, Client) {
    let (space, keyring) = new_space();
    let one = Client::join(&space, &keyring, service);
    let other = Client::join(&space, &keyring, service);
    (one, other)
}

/// A new device signs in to an account that already has data, and shows all of it.
pub fn a_new_device_for_an_existing_account(service: &mut impl Service) {
    let (space, keyring) = new_space();
    let mut first = Client::new(&space, &keyring);
    let lot = first.acquire("sol-ring-m3c-283", 2);
    first.apply(
        HOLDINGS,
        Some(&lot),
        "set_fields",
        json!({"condition": "lp"}),
    );
    let folder = first.apply("folders", None, "create", json!({"name": "Trades"}));
    let removed = first.apply("folders", None, "create", json!({"name": "Old"}));
    first.sync(service);
    first.apply("folders", Some(&removed), "delete", json!({}));
    first.sync(service);

    let mut second = Client::join(&space, &keyring, service);
    assert_eq!(second.quantity(&lot), 2);
    assert_eq!(second.fields(HOLDINGS, &lot).unwrap()["condition"], "lp");
    assert_eq!(second.fields("folders", &folder).unwrap()["name"], "Trades");
    assert_eq!(second.fields("folders", &removed), None);
    assert!(second.notices().is_empty());
    assert_converged(&mut first, &mut second, service);
}

/// Two devices each scan the same card while apart, and both copies are kept.
pub fn two_devices_scanning_the_same_card_offline(service: &mut impl Service) {
    let (mut one, mut other) = pair(service);
    one.acquire("lightning-bolt-sta-42", 1);
    other.acquire("lightning-bolt-sta-42", 1);
    assert_converged(&mut one, &mut other, service);
    assert_eq!(one.rows(HOLDINGS).len(), 2);
    assert_eq!(one.copies(), 2);
    assert_eq!(other.copies(), 2);
    assert!(one.notices().is_empty() && other.notices().is_empty());
}

/// Both devices change one row while apart. Edits to different fields both stand; where
/// both changed one field, the accepted value stands and the other is shown beside it.
pub fn the_same_field_changed_on_both(service: &mut impl Service) {
    let (mut one, mut other) = pair(service);
    let lot = one.acquire("black-lotus-lea-232", 1);
    assert_converged(&mut one, &mut other, service);

    one.apply(
        HOLDINGS,
        Some(&lot),
        "set_fields",
        json!({"condition": "lp", "location": "box"}),
    );
    other.apply(
        HOLDINGS,
        Some(&lot),
        "set_fields",
        json!({"condition": "mp", "note": "signed"}),
    );
    one.sync(service);
    other.sync(service);
    assert_converged(&mut one, &mut other, service);

    let merged = one.fields(HOLDINGS, &lot).unwrap();
    assert_eq!(merged["condition"], "lp");
    assert_eq!(merged["location"], "box");
    assert_eq!(merged["note"], "signed");
    let conflict = json!({"fields": {"condition": {"mine": "mp", "theirs": "lp"}}});
    assert_eq!(other.noticed("field_conflict"), [(lot, conflict)]);
    assert!(one.notices().is_empty());
}

/// One device splits a lot while the other merges it. The second to arrive is refused and
/// undone, and no copy is counted twice.
pub fn a_split_on_one_device_and_a_merge_of_the_same_lot_on_the_other(service: &mut impl Service) {
    let (mut one, mut other) = pair(service);
    let lot = one.acquire("sol-ring-c21-263", 3);
    let second = one.acquire("sol-ring-c21-263", 2);
    assert_converged(&mut one, &mut other, service);

    let lots = |ids: &[&str]| -> Vec<Value> {
        ids.iter()
            .map(|id| json!({"id": id, "product_id": "sol-ring-c21-263"}))
            .collect()
    };
    let split = json!({
        "date": "2026-12-01",
        "entries": [{"holding_id": lot, "qty": -3}, {"holding_id": "part-one", "qty": 1}, {"holding_id": "part-two", "qty": 2}],
        "holdings": lots(&["part-one", "part-two"]),
    });
    let merge = json!({
        "date": "2026-12-01",
        "entries": [{"holding_id": lot, "qty": -3}, {"holding_id": second, "qty": -2}, {"holding_id": "joined", "qty": 5}],
        "holdings": lots(&["joined"]),
    });
    one.apply(LEDGER, None, "split", split);
    let merged = other.apply(LEDGER, None, "merge", merge.clone());
    assert_eq!(other.quantity("joined"), 5);
    one.sync(service);
    other.sync(service);
    assert_converged(&mut one, &mut other, service);

    for client in [&mut one, &mut other] {
        let held =
            [&lot, "part-one", "part-two", &second, "joined"].map(|lot| client.quantity(lot));
        assert_eq!(held, [0, 1, 2, 2, 0]);
        assert_eq!(client.copies(), 5);
        assert_eq!(client.fields(HOLDINGS, "joined"), None);
    }
    let refused = other.noticed("refused");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, merged);
    assert_eq!(refused[0].1["code"], "sync.lot_consumed");
    assert!(one.notices().is_empty());

    // The lot is spent on this device too now, so the merge is refused before it is queued.
    let again = other.try_apply(LEDGER, None, "merge", merge);
    assert_eq!(again.problems[0].code, "sync.lot_consumed");
}

/// One device deletes a row while the other edits it. A deletion that was accepted first
/// stands, and the edit is shown to its maker; an edit that was accepted first stands, and
/// the row comes back on the device that deleted it.
pub fn a_deletion_seen_by_one_device_while_the_other_edits_the_row(service: &mut impl Service) {
    let (mut one, mut other) = pair(service);
    let deleted_first = one.apply("folders", None, "create", json!({"name": "Bulk"}));
    let edited_first = one.apply("folders", None, "create", json!({"name": "Cube"}));
    assert_converged(&mut one, &mut other, service);

    one.apply("folders", Some(&deleted_first), "delete", json!({}));
    other.apply(
        "folders",
        Some(&deleted_first),
        "set_fields",
        json!({"name": "Bulk rares"}),
    );
    one.sync(service);
    other.sync(service);
    assert_converged(&mut one, &mut other, service);
    assert_eq!(other.fields("folders", &deleted_first), None);
    let gone = json!({"mine": {"name": "Bulk rares"}});
    assert_eq!(other.noticed("gone"), [(deleted_first, gone)]);

    one.apply("folders", Some(&edited_first), "delete", json!({}));
    other.apply(
        "folders",
        Some(&edited_first),
        "set_fields",
        json!({"name": "Vintage cube"}),
    );
    other.sync(service);
    one.sync(service);
    assert_converged(&mut one, &mut other, service);
    assert_eq!(
        one.fields("folders", &edited_first).unwrap()["name"],
        "Vintage cube"
    );
    assert_eq!(one.noticed("delete_conflict"), [(edited_first, json!({}))]);
}

/// A device comes back after the service stopped keeping the deletions it missed. It
/// downloads the space again, and what it did while away is kept.
pub fn a_device_offline_past_the_tombstone_window(service: &mut impl Service) {
    let (mut here, mut away) = pair(service);
    let removed = here.apply("folders", None, "create", json!({"name": "Sold"}));
    let kept = here.apply("folders", None, "create", json!({"name": "Decks"}));
    assert_converged(&mut here, &mut away, service);

    away.apply(
        "folders",
        Some(&kept),
        "set_fields",
        json!({"name": "Decks, built"}),
    );
    let made = away.apply(
        "folders",
        None,
        "create",
        json!({"name": "Made while away"}),
    );
    let scanned = away.acquire("sol-ring-m3c-283", 1);
    here.apply("folders", Some(&removed), "delete", json!({}));
    here.sync(service);
    service.expire_tombstones(&away.space.clone());

    away.sync(service);
    assert_eq!(away.fields("folders", &removed), None);
    assert_converged(&mut here, &mut away, service);
    assert_eq!(
        here.fields("folders", &kept).unwrap()["name"],
        "Decks, built"
    );
    assert_eq!(
        here.fields("folders", &made).unwrap()["name"],
        "Made while away"
    );
    assert_eq!(here.quantity(&scanned), 1);
}

/// The service stops taking writes from an old client. The old client keeps its queue,
/// still reads, and sends the queue once it is updated.
pub fn an_old_client_meeting_a_new_service(service: &mut impl Service) {
    let (mut old, mut new) = pair(service);
    new.version = "2.0.0".to_owned();
    service.require_client("2.0.0");

    let lot = old.acquire("sol-ring-m3c-283", 1);
    let theirs = new.acquire("lightning-bolt-sta-42", 4);
    new.sync(service);
    new.sync(service);

    let refused = old.sync(service);
    assert_eq!(refused.state, SyncState::UpdateRequired);
    assert_eq!(refused.queued, 2, "the transaction and its lot both wait");
    assert_eq!(old.quantity(&lot), 1, "the device still shows what it did");
    assert_eq!(old.quantity(&theirs), 4, "and still reads what others did");

    old.version = "2.0.0".to_owned();
    assert_eq!(old.sync(service).state, SyncState::Idle);
    assert_converged(&mut old, &mut new, service);
    assert_eq!(new.quantity(&lot), 1);
}

/// The service refuses a ledger entry: two devices made the same transaction while apart,
/// as when both import one file. The second is undone and nothing is counted twice.
pub fn a_refused_ledger_entry(service: &mut impl Service) {
    let (mut one, mut other) = pair(service);
    let import = |lot: &str| {
        json!({
            "date": "2026-12-01",
            "entries": [{"holding_id": lot, "qty": 4}],
            "holdings": [{"id": lot, "product_id": "lightning-bolt-sta-42"}],
            "source": "import",
        })
    };
    one.apply(LEDGER, Some("import-row-1"), "acquire", import("first-lot"));
    other.apply(
        LEDGER,
        Some("import-row-1"),
        "acquire",
        import("second-lot"),
    );
    assert_eq!(other.quantity("second-lot"), 4);
    one.sync(service);
    other.sync(service);
    assert_converged(&mut one, &mut other, service);

    for client in [&mut one, &mut other] {
        assert_eq!(client.copies(), 4);
        assert_eq!(client.quantity("first-lot"), 4);
        assert_eq!(
            client.fields(HOLDINGS, "second-lot"),
            None,
            "the refused entry's lot was never sent"
        );
        assert_eq!(client.rows(LEDGER).len(), 1);
    }
    let refused = other.noticed("refused");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].1["code"], "sync.row_exists");
    assert_eq!(
        refused[0].1["mine"]["entries"][0]["holding_id"],
        "second-lot"
    );

    // The queue is not stuck behind the refusal.
    let next = other.acquire("black-lotus-lea-232", 1);
    assert_converged(&mut one, &mut other, service);
    assert_eq!(one.quantity(&next), 1);
}

/// The account is erased while a device is away. When the device next reaches the service
/// its local database is emptied, and it is told to remove its keys.
pub fn the_account_erased_while_a_device_is_offline(service: &mut impl Service) {
    let (mut here, mut away) = pair(service);
    here.acquire("sol-ring-m3c-283", 1);
    assert_converged(&mut here, &mut away, service);
    away.acquire("black-lotus-lea-232", 1);
    away.apply("folders", None, "create", json!({"name": "Unsent"}));
    service.erase(&away.space.clone());

    let erased = away.sync(service);
    assert_eq!(erased.state, SyncState::Erased);
    assert_eq!((erased.queued, erased.notices), (0, 0));
    for entity in [HOLDINGS, LEDGER, "folders", LIST_VERSIONS] {
        assert!(crate::rows(&mut away.store, entity).rows.is_empty());
    }
    // A device with nothing to send learns of it when it asks what it lacks.
    assert_eq!(here.sync(service).state, SyncState::Erased);
}

/// The space's key is rotated. The device that rotates it seals its versioned rows again
/// under the new key, and a device that joins afterwards finds them under it. A ledger
/// transaction is written once, so it stays under the old key, which stays held.
pub fn a_space_key_rotated(service: &mut impl Service) {
    let (space, keyring) = new_space();
    let mut one = Client::new(&space, &keyring);
    let folder = one.apply("folders", None, "create", json!({"name": "Trades"}));
    one.acquire("sol-ring-m3c-283", 2);
    one.sync(service);

    let master = new_account("case-user").master_key.expect("a master key");
    let rotated = new_space_key(&space, &master).key.expect("a space key");
    let old = keyring.current;
    one.keyring.current.clone_from(&rotated.key_id);
    one.keyring.keys.push(rotated);
    let resealed = crate::reseal(&mut one.store, &one.keyring);
    assert!(resealed.problems.is_empty(), "{:?}", resealed.problems);
    // The folder and the lot are sent again; the transaction cannot be.
    assert_eq!((resealed.queued, &resealed.held), (2, &vec![old.clone()]));
    one.sync(service);

    let mut other = Client::join(&space, &one.keyring, service);
    assert_converged(&mut one, &mut other, service);
    assert_eq!(
        other.fields("folders", &folder).expect("the folder")["name"],
        "Trades"
    );
    for device in [&mut one, &mut other] {
        let resealed = crate::reseal(&mut device.store, &device.keyring);
        assert_eq!((resealed.queued, &resealed.held), (0, &vec![old.clone()]));
    }
}

/// A case: what it shows, and the function that runs it.
pub type Case<S> = (&'static str, fn(&mut S));

/// Every case, for a test that runs each against a new service.
pub fn all<S: Service>() -> [Case<S>; 10] {
    [
        (
            "a new device for an existing account",
            a_new_device_for_an_existing_account,
        ),
        (
            "two devices scanning the same card offline",
            two_devices_scanning_the_same_card_offline,
        ),
        (
            "the same field changed on both",
            the_same_field_changed_on_both,
        ),
        (
            "a split on one device and a merge of the same lot on the other",
            a_split_on_one_device_and_a_merge_of_the_same_lot_on_the_other,
        ),
        (
            "a deletion seen by one device while the other edits the row",
            a_deletion_seen_by_one_device_while_the_other_edits_the_row,
        ),
        (
            "a device offline past the tombstone window",
            a_device_offline_past_the_tombstone_window,
        ),
        (
            "an old client meeting a new service",
            an_old_client_meeting_a_new_service,
        ),
        ("a refused ledger entry", a_refused_ledger_entry),
        (
            "the account erased while a device is offline",
            the_account_erased_while_a_device_is_offline,
        ),
        ("a space key rotated", a_space_key_rotated),
    ]
}
