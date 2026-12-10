//! The saved cards in a local database: what saves a copy, how copies merge into lots and
//! move between them, what the trace keeps, the repair of a move a crash cut short, and
//! collection imports, run again and undone.

use std::cell::Cell;
use std::path::PathBuf;

use riffle_core_api::{
    Condition, Decision, Holding, Imported, Lot, Moment, NameRow, NewScan, Operation, Printing,
    ProductRow, Saved, ScanMode,
};
use riffle_core_lists::Resolver;
use riffle_core_store::Store;
use riffle_core_sync as sync;

const SPACE: &str = "0c7d2a44-93b8-4c0e-8f3e-6a1d9b6e2f02";

/// A local database for one test, with a clock that moves one second each time it is read.
struct Device {
    path: PathBuf,
    clock: Cell<i64>,
}

impl Device {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("riffle-scan-{name}-{}.db", std::process::id()));
        sync::sign_out(path.to_str().unwrap());
        let device = Self {
            path,
            clock: Cell::new(1_796_169_600_000),
        };
        device.open();
        device
    }

    fn database(&self) -> &str {
        self.path.to_str().unwrap()
    }

    fn now(&self) -> Moment {
        let milliseconds = self.clock.get();
        self.clock.set(milliseconds + 1000);
        Moment {
            milliseconds,
            utc_offset: -18_000,
        }
    }

    fn open(&self) -> Saved {
        let opened = riffle_core_scan::open(self.database(), SPACE, &self.now());
        assert_eq!(opened.problems, Vec::new());
        opened
    }

    fn record(&self, decision: Decision, offered: Option<Holding>) -> String {
        let scan = NewScan {
            decision,
            offered,
            score: Some(0.9),
            method: Some("m-v1".to_owned()),
        };
        let recorded = riffle_core_scan::record(self.database(), &scan, &self.now());
        assert_eq!(recorded.problems, Vec::new());
        recorded.scan_id.unwrap()
    }

    fn place(&self, scan: &str, holding: &Holding) {
        let placed = riffle_core_scan::place(self.database(), scan, holding, &self.now());
        assert_eq!(placed.problems, Vec::new());
    }

    fn remove(&self, scan: &str) {
        let removed = riffle_core_scan::remove(self.database(), scan, &self.now());
        assert_eq!(removed.problems, Vec::new());
    }

    fn saved(&self) -> Saved {
        let saved = riffle_core_scan::read(self.database());
        assert_eq!(saved.problems, Vec::new());
        saved
    }

    fn lots(&self) -> Vec<Lot> {
        self.saved().lots
    }

    fn holdings(&self) -> Vec<Holding> {
        self.lots().into_iter().map(|lot| lot.holding).collect()
    }

    fn queued(&self) -> u32 {
        sync::with_existing(self.database(), sync::status).queued
    }

    fn apply(&self, operation: Operation) {
        let applied = sync::with_existing(self.database(), |store| sync::apply(store, &operation));
        assert_eq!(applied.problems, Vec::new());
    }

    fn row_ids(&self, entity: &str) -> Vec<String> {
        let rows = sync::with_existing(self.database(), |store| sync::rows(store, entity));
        rows.rows.into_iter().map(|row| row.id).collect()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        sync::sign_out(self.database());
    }
}

fn printing(card_id: &str, edition: &str) -> Printing {
    Printing {
        game: "fab".to_owned(),
        card_id: Some(card_id.to_owned()),
        name: "Placeholder Card".to_owned(),
        set_code: card_id[..3].to_owned(),
        edition: Some(edition.to_owned()),
        collector_number: Some(card_id[3..].to_owned()),
        art_variation: None,
        pitch: None,
        language: "en".to_owned(),
        frame: None,
        border: None,
        promo: None,
    }
}

fn holding(printing: Printing) -> Holding {
    Holding {
        printing,
        finish: "normal".to_owned(),
        condition: None,
    }
}

fn alpha() -> Holding {
    holding(printing("AAA001", "alpha"))
}

fn first() -> Holding {
    holding(printing("AAA001", "first"))
}

#[test]
fn an_accepted_scan_is_saved_as_the_printing_offered_in_a_lot_of_one() {
    let device = Device::new("accepted");
    let scan = device.record(Decision::Accepted, Some(alpha()));
    let saved = device.saved();
    assert_eq!(saved.lots.len(), 1);
    assert_eq!(
        (&saved.lots[0].holding, saved.lots[0].quantity),
        (&alpha(), 1)
    );
    assert_eq!(saved.scans[0].id, scan);
    assert_eq!(saved.scans[0].lot_id.as_ref(), Some(&saved.lots[0].id));
    assert_eq!(saved.scans[0].saved, Some(alpha()));
    assert_eq!(saved.lots[0].newest_scan, Some(scan));
}

#[test]
fn a_scan_asked_about_or_refused_saves_nothing_until_a_person_places_it() {
    let device = Device::new("asked");
    let asked = device.record(Decision::Asked, Some(alpha()));
    device.record(Decision::Refused, None);
    assert_eq!(device.lots(), Vec::new());
    assert!(
        device
            .saved()
            .scans
            .iter()
            .all(|scan| scan.saved.is_none() && scan.lot_id.is_none())
    );
    device.place(&asked, &first());
    assert_eq!(device.holdings(), vec![first()]);
    assert!(device.saved().scans[0].corrected);
}

#[test]
fn the_scanner_cannot_accept_a_card_without_naming_a_printing() {
    let device = Device::new("unnamed");
    let scan = NewScan {
        decision: Decision::Accepted,
        offered: None,
        score: None,
        method: None,
    };
    let recorded = riffle_core_scan::record(device.database(), &scan, &device.now());
    assert_eq!(recorded.problems[0].code, "scan.accepted_without_printing");
    assert_eq!(device.saved().scans, Vec::new());
}

#[test]
fn a_card_typed_with_no_index_is_recorded_as_manual() {
    let device = Device::new("manual");
    let scan = NewScan {
        decision: Decision::Asked,
        offered: None,
        score: None,
        method: None,
    };
    riffle_core_scan::record(device.database(), &scan, &device.now());
    assert_eq!(device.saved().scans[0].method, riffle_core_scan::MANUAL);
}

#[test]
fn copies_alike_in_every_column_merge_into_one_lot_that_keeps_its_id_and_first_time() {
    let device = Device::new("merging");
    device.record(Decision::Accepted, Some(alpha()));
    let before = device.lots().remove(0);
    let newest = device.record(Decision::Accepted, Some(alpha()));
    let after = device.lots();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].quantity, 2);
    assert_eq!(after[0].id, before.id);
    assert_eq!(after[0].first_saved, before.first_saved);
    assert!(after[0].last_changed > before.last_changed);
    assert_eq!(after[0].newest_scan, Some(newest));
}

#[test]
fn a_copy_scanned_with_its_frame_border_and_promo_joins_the_lot_saved_without_them() {
    let device = Device::new("labelled");
    device.record(Decision::Accepted, Some(alpha()));
    let mut scanned = alpha();
    scanned.printing.frame = Some("2015".to_owned());
    scanned.printing.border = Some("black".to_owned());
    scanned.printing.promo = Some(false);
    let newest = device.record(Decision::Accepted, Some(scanned));
    device.place(&newest, &alpha());
    let saved = device.saved();
    assert_eq!(device.holdings(), vec![alpha()]);
    assert_eq!(saved.lots[0].quantity, 2);
    assert!(!saved.scans.iter().any(|scan| scan.corrected));
}

#[test]
fn copies_that_differ_in_any_one_column_stay_in_lots_of_their_own() {
    let mut others = vec![first()];
    let mut changed = |change: fn(&mut Holding)| {
        let mut other = alpha();
        change(&mut other);
        others.push(other);
    };
    changed(|other| other.finish = "rainbow-foil".to_owned());
    changed(|other| other.condition = Some(Condition::LightlyPlayed));
    changed(|other| other.printing.art_variation = Some("extended-art".to_owned()));
    changed(|other| other.printing.pitch = Some(1));
    changed(|other| other.printing.language = "fr".to_owned());
    changed(|other| other.printing.collector_number = None);
    for (number, other) in others.into_iter().enumerate() {
        let device = Device::new(&format!("apart-{number}"));
        device.record(Decision::Accepted, Some(alpha()));
        device.record(Decision::Accepted, Some(other.clone()));
        assert_eq!(device.holdings(), vec![alpha(), other]);
    }
}

#[test]
fn every_lot_and_scan_is_still_there_after_the_database_is_opened_again() {
    let device = Device::new("reopened");
    device.record(Decision::Accepted, Some(alpha()));
    device.record(Decision::Accepted, Some(alpha()));
    let asked = device.record(Decision::Asked, Some(first()));
    let mut foil = first();
    foil.finish = "cold-foil".to_owned();
    device.place(&asked, &foil);
    device.record(Decision::Refused, None);
    let before = device.saved();
    let reopened = device.open();
    assert_eq!(
        (reopened.lots, reopened.scans),
        (before.lots.clone(), before.scans)
    );
    assert_eq!(
        before
            .lots
            .iter()
            .map(|lot| lot.quantity)
            .collect::<Vec<_>>(),
        [2, 1]
    );
}

#[test]
fn correcting_a_copy_moves_that_one_copy_to_the_right_lot_and_keeps_the_decision() {
    let device = Device::new("correcting");
    device.record(Decision::Accepted, Some(alpha()));
    let wrong = device.record(Decision::Accepted, Some(alpha()));
    let before = device.saved().scans[1].clone();
    device.place(&wrong, &first());
    assert_eq!(device.holdings(), vec![alpha(), first()]);
    assert_eq!(
        device
            .lots()
            .iter()
            .map(|lot| lot.quantity)
            .collect::<Vec<_>>(),
        [1, 1]
    );
    let after = device.saved().scans[1].clone();
    assert_eq!(after.saved, Some(first()));
    assert!(after.corrected);
    assert_eq!(
        (
            after.decision,
            after.offered,
            after.score,
            after.method,
            after.scanned_at
        ),
        (
            before.decision,
            before.offered,
            before.score,
            before.method,
            before.scanned_at
        )
    );
}

#[test]
fn a_change_of_condition_alone_is_no_correction() {
    let device = Device::new("condition");
    let scan = device.record(Decision::Accepted, Some(alpha()));
    let mut damaged = alpha();
    damaged.condition = Some(Condition::Damaged);
    device.place(&scan, &damaged);
    assert!(!device.saved().scans[0].corrected);
}

#[test]
fn a_lot_left_with_no_copies_is_kept_and_not_listed() {
    let device = Device::new("emptied");
    let scan = device.record(Decision::Accepted, Some(alpha()));
    let left = device.lots().remove(0).id;
    let mut foil = alpha();
    foil.finish = "cold-foil".to_owned();
    device.place(&scan, &foil);
    assert_eq!(device.holdings(), vec![foil]);
    assert!(device.row_ids("holdings").contains(&left));
    // A copy that goes back to the holding goes back to its lot.
    device.place(&scan, &alpha());
    assert_eq!(device.lots().remove(0).id, left);
    assert_eq!(device.row_ids("holdings").len(), 2);
}

#[test]
fn a_copy_taken_out_leaves_its_scan_in_the_trace_with_nothing_saved() {
    let device = Device::new("removing");
    let scan = device.record(Decision::Accepted, Some(alpha()));
    device.remove(&scan);
    assert_eq!(device.lots(), Vec::new());
    let traced = device.saved().scans.remove(0);
    assert_eq!(
        (traced.decision, traced.saved, traced.corrected),
        (Decision::Accepted, None, false)
    );
}

#[test]
fn placing_a_scan_the_database_does_not_hold_is_refused_and_saves_nothing() {
    let device = Device::new("stranger");
    let placed = riffle_core_scan::place(device.database(), "nobody", &alpha(), &device.now());
    assert_eq!(placed.problems[0].code, "scan.unknown_scan");
    assert_eq!(device.lots(), Vec::new());
}

#[test]
fn a_moment_that_cannot_be_written_records_nothing() {
    let device = Device::new("clock");
    let scan = NewScan {
        decision: Decision::Asked,
        offered: None,
        score: None,
        method: None,
    };
    let before = Moment {
        milliseconds: -1,
        utc_offset: 0,
    };
    let recorded = riffle_core_scan::record(device.database(), &scan, &before);
    assert_eq!(recorded.problems[0].code, "scan.time_invalid");
    assert_eq!(device.saved().scans, Vec::new());
}

#[test]
fn the_two_files_agree_on_every_lot() {
    let device = Device::new("agree");
    for offered in [
        alpha(),
        alpha(),
        first(),
        holding(printing("BBB002", "unlimited")),
    ] {
        device.record(Decision::Accepted, Some(offered));
    }
    device.record(Decision::Refused, None);
    let saved = device.saved();
    let collection = riffle_core_scan::collection_csv(&saved.lots).text;
    let trace = riffle_core_scan::scan_trace_csv(&saved.scans).text;
    let rows = |text: &str| -> Vec<Vec<String>> {
        let lines = text.lines().skip(1);
        lines
            .map(|line| line.split(',').map(str::to_owned).collect())
            .collect()
    };
    let (lots, scans) = (rows(&collection), rows(&trace));
    assert_eq!((lots.len(), scans.len()), (3, 5));
    for lot in &lots {
        let in_lot = scans.iter().filter(|scan| scan[8] == lot[0]).count();
        assert_eq!(lot[15], in_lot.to_string());
    }
}

#[test]
fn copies_move_by_ledger_transactions_queued_for_the_service() {
    let device = Device::new("ledger");
    let scan = device.record(Decision::Accepted, Some(alpha()));
    device.place(&scan, &first());
    assert_eq!(device.row_ids("ledger_transactions").len(), 2);
    assert_eq!(device.row_ids("holdings").len(), 2);
    assert!(device.queued() > 0);
}

#[test]
fn times_are_kept_to_the_millisecond_with_their_offset() {
    let device = Device::new("times");
    let at = Moment {
        milliseconds: 1_796_169_731_123,
        utc_offset: -18_000,
    };
    let scan = NewScan {
        decision: Decision::Accepted,
        offered: Some(alpha()),
        score: None,
        method: None,
    };
    riffle_core_scan::record(device.database(), &scan, &at);
    let saved = device.open();
    assert_eq!(saved.scans[0].scanned_at, "2026-12-01T19:02:11.123-05:00");
    assert_eq!(saved.lots[0].first_saved, "2026-12-01T19:02:11.123-05:00");
}

/// The ledger transaction of a move written alone, as a store that wrote a move in more
/// than one step could leave it: the copy goes to a new lot of `to`, and the scan's row
/// still names the old lot.
fn first_step_of_a_move(device: &Device, scan: &str, from: &str, to: &Holding) -> String {
    let lot = "0192f3a0-7c1e-7a10-8000-0000000000ff";
    let time = "2026-12-01T19:01:00.000-05:00";
    let transaction = serde_json::json!({
        "entries": [{"holding_id": from, "qty": -1}, {"holding_id": lot, "qty": 1}],
        "date": "2026-12-01",
        "recorded_at": time,
        "scan_id": scan,
        "holdings": [{"id": lot, "holding": to, "first_saved": time, "last_changed": time}],
    });
    device.apply(Operation {
        entity: "ledger_transactions".to_owned(),
        row_id: None,
        operation: "adjust".to_owned(),
        fields: transaction.to_string(),
    });
    lot.to_owned()
}

#[test]
fn opening_finishes_a_move_a_crash_cut_short() {
    let device = Device::new("half-moved");
    let scan = device.record(Decision::Accepted, Some(alpha()));
    let from = device.lots().remove(0).id;
    let to = first_step_of_a_move(&device, &scan, &from, &first());
    assert_eq!(device.saved().scans[0].lot_id, Some(from.clone()));
    let reopened = device.open();
    assert_eq!(
        reopened
            .lots
            .iter()
            .map(|lot| &lot.holding)
            .collect::<Vec<_>>(),
        [&first()]
    );
    assert_eq!(reopened.scans[0].lot_id, Some(to.clone()));
    // The lot the copy left is kept, emptied.
    let mut kept = device.row_ids("holdings");
    let mut both = [from, to];
    kept.sort();
    both.sort();
    assert_eq!(kept, both);
}

#[test]
fn opening_saves_an_accepted_scan_a_crash_left_unsaved() {
    let device = Device::new("unsaved");
    let row = serde_json::json!({
        "scanned_at": "2026-12-01T19:01:00.000-05:00",
        "decision": "accepted",
        "offered": alpha(),
        "method": "m-v1",
    });
    device.apply(Operation {
        entity: "scans".to_owned(),
        row_id: Some("0192f3a0-7c1e-7a10-8000-000000000101".to_owned()),
        operation: "create".to_owned(),
        fields: row.to_string(),
    });
    let reopened = device.open();
    assert_eq!(
        reopened
            .lots
            .iter()
            .map(|lot| &lot.holding)
            .collect::<Vec<_>>(),
        [&alpha()]
    );
    assert_eq!(reopened.scans[0].lot_id, Some(reopened.lots[0].id.clone()));
}

#[test]
fn opening_a_database_whose_moves_all_finished_changes_nothing() {
    let device = Device::new("clean");
    let scan = device.record(Decision::Asked, Some(alpha()));
    device.record(Decision::Accepted, Some(first()));
    device.place(&scan, &alpha());
    device.remove(&scan);
    let queued = device.queued();
    let reopened = device.open();
    assert_eq!(device.queued(), queued);
    assert_eq!(
        reopened
            .lots
            .iter()
            .map(|lot| &lot.holding)
            .collect::<Vec<_>>(),
        [&first()]
    );
}

#[test]
fn a_row_not_in_the_form_this_version_reads_is_a_problem() {
    let device = Device::new("unreadable");
    device.apply(Operation {
        entity: "scans".to_owned(),
        row_id: Some("odd".to_owned()),
        operation: "create".to_owned(),
        fields: r#"{"product_id": "x"}"#.to_owned(),
    });
    let saved = riffle_core_scan::read(device.database());
    assert_eq!(saved.problems[0].code, "scan.row_unreadable");
}

#[test]
fn a_session_keeps_its_settings_across_an_opening_and_starts_from_the_usual_ones() {
    let device = Device::new("settings");
    let usual = riffle_core_scan::settings(device.database());
    assert_eq!(usual.problems, Vec::new());
    assert_eq!(usual.settings.scan.mode, ScanMode::Ask);
    assert_eq!(usual.settings.scan.candidates, 3);
    assert_eq!(
        (usual.settings.finish.as_str(), usual.settings.welcomed),
        ("normal", false)
    );
    let mut settings = usual.settings;
    settings.scan.mode = ScanMode::FirstMatch;
    settings.scan.set_lock = Some("WTR".to_owned());
    settings.finish = "cold-foil".to_owned();
    settings.condition = Some(Condition::NearMint);
    settings.welcomed = true;
    let kept = riffle_core_scan::keep_settings(device.database(), &settings);
    assert_eq!(kept.problems, Vec::new());
    device.open();
    assert_eq!(
        riffle_core_scan::settings(device.database()).settings,
        settings
    );
}

#[test]
fn settings_that_cannot_be_read_give_the_usual_ones_and_say_so() {
    let device = Device::new("odd-settings");
    let mut store = Store::open_existing(device.database()).unwrap();
    store
        .transaction(|tables| tables.set_meta("scan_settings", "{"))
        .unwrap();
    let read = riffle_core_scan::settings(device.database());
    assert_eq!(read.problems[0].code, "scan.settings_unreadable");
    assert_eq!(read.settings.scan.mode, ScanMode::Ask);
}

#[test]
fn a_path_with_no_database_is_a_problem_and_not_a_new_database() {
    let path = std::env::temp_dir().join(format!("riffle-scan-missing-{}.db", std::process::id()));
    let read = riffle_core_scan::read(path.to_str().unwrap());
    assert_eq!(read.problems[0].code, "store.unavailable");
    assert!(!path.exists());
}

/// The made-up Magic release the contracts match against: its names and products.
fn release() -> (Vec<NameRow>, Vec<ProductRow>) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/fixtures/mtg.json"
    );
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let names = serde_json::from_value(fixture["names"].clone()).unwrap();
    (
        names,
        serde_json::from_value(fixture["products"].clone()).unwrap(),
    )
}

/// A ManaBox export: two rows of one printing, a card matched by its name alone, a card no
/// release holds, and a row whose quantity cannot be read.
const MANABOX: &str = "Binder Name,Binder Type,Name,Set code,Set name,Collector number,Foil,Rarity,Quantity,ManaBox ID,Scryfall ID,Purchase price,Misprint,Altered,Signed,Condition,Language,Proxy,Purchase price currency,Added\n\
Trade,binder,Sol Ring,c21,Commander 2021,263,normal,uncommon,2,1,,,false,false,false,near_mint,en,false,USD,2026-11-01\n\
Trade,binder,Sol Ring,c21,Commander 2021,263,normal,uncommon,1,2,,,false,false,false,near_mint,en,false,USD,2026-11-01\n\
Trade,binder,Black Lotus,lea,Limited Edition Alpha,232,normal,rare,1,3,,,false,false,false,near_mint,en,false,USD,2026-11-01\n\
Trade,binder,Mox Unheard,zzz,Nowhere,1,normal,rare,1,4,,,false,false,false,near_mint,en,false,USD,2026-11-01\n\
Trade,binder,Lightning Bolt,sta,Strixhaven Mystical Archive,42,normal,rare,many,5,,,false,false,false,near_mint,en,false,USD,2026-11-01\n";

impl Device {
    fn import(&self, names: &[NameRow], products: &[ProductRow]) -> Imported {
        self.import_file(MANABOX, names, products)
    }

    fn import_file(&self, text: &str, names: &[NameRow], products: &[ProductRow]) -> Imported {
        let release = Some("fixture".to_owned());
        let file = Some("ManaBox.csv".to_owned());
        riffle_core_scan::import_collection(
            self.database(),
            "mtg",
            text,
            file,
            None,
            &Resolver::new(names, products),
            release,
            &self.now(),
        )
    }

    /// How many copies each lot holds, most first.
    fn quantities(&self) -> Vec<u32> {
        let mut quantities: Vec<u32> = self.lots().into_iter().map(|lot| lot.quantity).collect();
        quantities.sort_unstable_by(|one, other| other.cmp(one));
        quantities
    }
}

fn counts(imported: &Imported) -> [u32; 6] {
    let Imported {
        matched,
        ambiguous,
        unmatched,
        unreadable,
        other_game,
        copies,
        ..
    } = imported;
    [
        *matched,
        *ambiguous,
        *unmatched,
        *unreadable,
        *other_game,
        *copies,
    ]
}

#[test]
fn an_import_keeps_every_row_and_adds_the_copies_it_matched_in_one_transaction() {
    let device = Device::new("import");
    let (names, products) = release();
    let imported = device.import(&names, &products);
    assert_eq!(imported.problems, Vec::new());
    assert_eq!(counts(&imported), [3, 0, 1, 1, 0, 4]);
    // The two rows of one printing join one lot.
    assert_eq!(device.quantities(), [3, 1]);
    assert_eq!(device.row_ids("imports").len(), 1);
    assert_eq!(device.row_ids("import_rows").len(), 5);
    assert_eq!(device.row_ids("ledger_transactions").len(), 1);

    let again = device.import(&names, &products);
    assert_eq!(again.problems[0].code, "collection.import_exists");
    assert_eq!(device.quantities(), [3, 1]);
}

#[test]
fn an_import_run_again_adds_only_the_rows_that_match_now() {
    let device = Device::new("import-rerun");
    let (names, products) = release();
    let imported = device.import(&[], &[]);
    assert_eq!(counts(&imported), [0, 0, 4, 1, 0, 0]);
    assert!(device.lots().is_empty());
    let import_id = imported.import_id.unwrap();
    let rerun = |names: &[NameRow], products: &[ProductRow]| {
        riffle_core_scan::rerun_import(
            device.database(),
            &import_id,
            &Resolver::new(names, products),
            Some("fixture".to_owned()),
            &device.now(),
        )
    };
    assert_eq!(counts(&rerun(&names, &products)), [3, 0, 1, 1, 0, 4]);
    assert_eq!(counts(&rerun(&names, &products)), [3, 0, 1, 1, 0, 0]);
    assert_eq!(device.quantities(), [3, 1]);
}

#[test]
fn an_undone_import_takes_back_its_copies_and_may_be_imported_again() {
    let device = Device::new("import-undo");
    let (names, products) = release();
    let import_id = device.import(&names, &products).import_id.unwrap();
    let scan = device.record(Decision::Accepted, Some(alpha()));
    let lots = device.row_ids("holdings");
    let undone = riffle_core_scan::undo_import(device.database(), &import_id, &device.now());
    assert_eq!(undone.problems, Vec::new());
    assert_eq!(undone.copies, 4);
    // Only the scanned copy is left, and the import's lots are kept, emptied.
    assert_eq!(device.holdings(), [alpha()]);
    assert_eq!(device.row_ids("holdings"), lots);
    let twice = riffle_core_scan::undo_import(device.database(), &import_id, &device.now());
    assert_eq!(twice.problems[0].code, "collection.import_undone");
    let rerun = riffle_core_scan::rerun_import(
        device.database(),
        &import_id,
        &Resolver::new(&names, &products),
        None,
        &device.now(),
    );
    assert_eq!(rerun.problems[0].code, "collection.import_undone");

    let again = device.import(&names, &products);
    assert_eq!(again.problems, Vec::new());
    assert_ne!(again.import_id.unwrap(), import_id);
    assert_eq!(device.quantities().iter().sum::<u32>(), 5);
    device.remove(&scan);
}

#[test]
fn an_import_whose_copies_were_sold_is_not_undone() {
    let device = Device::new("import-sold");
    let (names, products) = release();
    let import_id = device.import(&names, &products).import_id.unwrap();
    let lots = device.lots();
    let lot = lots
        .iter()
        .find(|lot| lot.quantity == 1)
        .unwrap()
        .id
        .clone();
    device.apply(Operation {
        entity: "ledger_transactions".to_owned(),
        row_id: None,
        operation: "dispose".to_owned(),
        fields:
            serde_json::json!({"date": "2026-12-02", "entries": [{"holding_id": lot, "qty": -1}]})
                .to_string(),
    });
    let undone = riffle_core_scan::undo_import(device.database(), &import_id, &device.now());
    assert_eq!(undone.problems[0].code, "sync.not_enough");
    assert_eq!(device.quantities(), [3]);
}

#[test]
fn an_import_records_the_cost_its_file_states_and_keeps_the_copies_with_none_apart() {
    let device = Device::new("import-priced");
    let (names, products) = release();
    let header = MANABOX.lines().next().unwrap();
    let text = format!(
        "{header}\n\
Trade,binder,Sol Ring,c21,Commander 2021,263,normal,uncommon,2,1,,1.25,false,false,false,near_mint,en,false,usd,2026-11-01\n\
Trade,binder,Black Lotus,lea,Limited Edition Alpha,232,normal,rare,1,3,,0,false,false,false,near_mint,en,false,USD,2026-11-01\n"
    );
    let imported = device.import_file(&text, &names, &products);
    assert_eq!(imported.problems, Vec::new());
    assert_eq!(imported.copies, 3);
    assert_eq!(device.row_ids("ledger_transactions").len(), 2);
    let sol_ring = device
        .lots()
        .into_iter()
        .find(|lot| lot.holding.printing.name == "Sol Ring")
        .unwrap();
    let sale = serde_json::json!({"date": "2026-12-02", "entries": [
        {"holding_id": sol_ring.id, "qty": -1, "amount": "-4", "currency": "USD"},
        {"account_id": "cash", "amount": "4", "currency": "USD"}]});
    device.apply(Operation {
        entity: "ledger_transactions".to_owned(),
        row_id: None,
        operation: "dispose".to_owned(),
        fields: sale.to_string(),
    });
    let ledger = sync::with_existing(device.database(), |store| {
        sync::rows(store, "ledger_transactions")
    });
    let gains = riffle_core_math::ledger::gains(&ledger.rows);
    assert_eq!(gains.problems, Vec::new());
    let [sold] = gains.lots.as_slice() else {
        panic!("one sale: {gains:?}")
    };
    let cost = sold.cost.as_ref().unwrap();
    assert_eq!(
        (cost.amount.as_str(), cost.currency.as_str()),
        ("1.25", "USD")
    );
}

#[test]
fn rows_of_no_copies_are_counted_on_the_import() {
    let device = Device::new("import-empty");
    let (names, products) = release();
    let header = MANABOX.lines().next().unwrap();
    let text = format!(
        "{header}\n\
Trade,binder,Sol Ring,c21,Commander 2021,263,normal,uncommon,0,1,,,false,false,false,near_mint,en,false,USD,2026-11-01\n\
Trade,binder,Black Lotus,lea,Limited Edition Alpha,232,normal,rare,,3,,,false,false,false,near_mint,en,false,USD,2026-11-01\n"
    );
    let imported = device.import_file(&text, &names, &products);
    assert_eq!((imported.skipped_empty, imported.copies), (2, 0));
}
