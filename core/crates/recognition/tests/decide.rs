//! The decision rule: what is accepted, what is asked about, and what is refused.

mod common;

use common::{BOLT, LOTUS, RING, TWIN, entries, entry, read, settings, spec, worn};
use proptest::prelude::*;
use riffle_core_api::{
    Code, IndexEntry, IndexSpec, Outcome, Scan, ScanMode, ScanReason, ScanSettings, Signals,
};
use riffle_core_recognition::decide;
use riffle_core_recognition::index::{Index, Layout, build};

fn scan_in(
    spec: &IndexSpec,
    entries: &[IndexEntry],
    fingerprint: &[u8],
    signals: &Signals,
    settings: &ScanSettings,
) -> Scan {
    let bytes = build(spec, entries).expect("the index is written");
    let layout = Layout::read(&bytes).expect("the index is read");
    decide(&Index::new(&bytes, &layout), fingerprint, signals, settings)
}

fn scan(fingerprint: &[u8], signals: &Signals, settings: &ScanSettings) -> Scan {
    scan_in(&spec(), &entries(), fingerprint, signals, settings)
}

fn close(one: f64, other: f64) -> bool {
    (one - other).abs() < 1e-12
}

#[test]
fn a_picture_that_matches_one_printing_clearly_is_accepted() {
    let scan = scan(&worn(BOLT, 3), &read(None, None), &settings());
    assert_eq!(scan.outcome, Outcome::Accept);
    assert_eq!(scan.product_id.as_deref(), Some("lightning-bolt-sta-42"));
    assert_eq!(scan.finish.as_deref(), Some("nonfoil"));
    assert!(close(scan.score, 61.0 / 64.0), "{}", scan.score);
    assert_eq!(scan.model_version.as_deref(), Some("bits-1"));
}

#[test]
fn two_printings_with_one_picture_are_asked_about_until_the_code_is_read() {
    let unread = scan(&RING, &read(None, None), &settings());
    assert_eq!(
        (unread.outcome, unread.reason),
        (Outcome::Ask, Some(ScanReason::ThinMargin))
    );
    assert_eq!(unread.margin, 0.0);
    let listed: Vec<&str> = unread
        .candidates
        .iter()
        .map(|candidate| candidate.product_id.as_str())
        .collect();
    assert_eq!(listed[..2], ["sol-ring-c21-263", "sol-ring-m3c-283"]);

    let told = scan(&RING, &read(Some("c21"), Some("263")), &settings());
    assert_eq!(told.outcome, Outcome::Accept);
    assert_eq!(told.product_id.as_deref(), Some("sol-ring-c21-263"));
}

#[test]
fn a_read_number_alone_tells_two_printings_apart_when_codes_do_not_veto() {
    let spec = IndexSpec {
        code_vetoes: false,
        ..spec()
    };
    let scan = scan_in(
        &spec,
        &entries(),
        &RING,
        &read(None, Some("0283")),
        &settings(),
    );
    assert_eq!(scan.outcome, Outcome::Accept);
    assert_eq!(scan.product_id.as_deref(), Some("sol-ring-m3c-283"));
    assert!(close(scan.margin, 0.15 / 0.75), "{}", scan.margin);
}

#[test]
fn a_pair_too_close_to_call_is_asked_about_unless_the_session_takes_the_first_match() {
    let asked = scan(&worn(TWIN, 2), &read(None, None), &settings());
    assert_eq!(
        (asked.outcome, asked.reason),
        (Outcome::Ask, Some(ScanReason::ThinMargin))
    );
    assert_eq!(asked.product_id, None);
    assert!(asked.margin < asked.required_margin);

    let first = ScanSettings {
        mode: ScanMode::FirstMatch,
        ..settings()
    };
    let taken = scan(&worn(TWIN, 2), &read(None, None), &first);
    assert_eq!(taken.outcome, Outcome::Accept);
    assert_eq!(taken.product_id.as_deref(), Some("twin-one"));
}

#[test]
fn a_card_the_index_does_not_hold_is_refused() {
    let unknown = [0x55; 8];
    let scan = scan(&unknown, &read(Some("STA"), Some("42")), &settings());
    assert_eq!(
        (scan.outcome, scan.reason),
        (Outcome::Refuse, Some(ScanReason::NoMatch))
    );
    assert_eq!(scan.product_id, None);
    assert!(scan.score < scan.threshold);
}

#[test]
fn text_that_agrees_does_not_carry_a_picture_that_does_not_match() {
    // The best this picture can do is far below the bar, and reading the right code and
    // number for a printing must not lift it over.
    let spec = IndexSpec {
        code_vetoes: false,
        ..spec()
    };
    let far = worn(LOTUS, 30);
    let signals = read(Some("LEA"), Some("232"));
    let scan = scan_in(&spec, &entries(), &far, &signals, &settings());
    assert_eq!(scan.outcome, Outcome::Refuse, "{scan:?}");
}

#[test]
fn a_code_that_names_another_printing_than_the_picture_is_asked_about() {
    let scan = scan(&BOLT, &read(Some("LEA"), None), &settings());
    assert_eq!(
        (scan.outcome, scan.reason),
        (Outcome::Ask, Some(ScanReason::CodeVeto))
    );
    let set_aside = scan.candidates.last().expect("the vetoed match is listed");
    assert_eq!(set_aside.product_id, "lightning-bolt-sta-42");
    assert_eq!(set_aside.excluded, Some(ScanReason::CodeVeto));
}

#[test]
fn a_code_the_index_does_not_hold_is_taken_as_a_misreading() {
    let scan = scan(&BOLT, &read(Some("5TA"), None), &settings());
    assert_eq!(scan.outcome, Outcome::Accept);
    assert_eq!(scan.product_id.as_deref(), Some("lightning-bolt-sta-42"));
}

#[test]
fn a_set_lock_keeps_other_sets_out_and_says_so() {
    let locked = ScanSettings {
        set_lock: Some("m3c".to_owned()),
        ..settings()
    };
    let ring = scan(&RING, &read(None, None), &locked);
    assert_eq!(ring.outcome, Outcome::Accept);
    assert_eq!(ring.product_id.as_deref(), Some("sol-ring-m3c-283"));

    let bolt = scan(&BOLT, &read(None, None), &locked);
    assert_eq!(
        (bolt.outcome, bolt.reason),
        (Outcome::Ask, Some(ScanReason::Lock))
    );
}

#[test]
fn a_language_lock_the_index_does_not_hold_matches_nothing() {
    let locked = ScanSettings {
        language_lock: Some("ja".to_owned()),
        ..settings()
    };
    let scan = scan(&BOLT, &read(None, None), &locked);
    assert_eq!(
        (scan.outcome, scan.reason),
        (Outcome::Ask, Some(ScanReason::Lock))
    );
}

#[test]
fn the_bars_are_the_indexs_own_numbers() {
    let worn = worn(BOLT, 8);
    let lenient = scan(&worn, &read(None, None), &settings());
    assert_eq!(lenient.outcome, Outcome::Accept);

    let strict = IndexSpec {
        threshold: 0.9,
        ..spec()
    };
    let scan = scan_in(&strict, &entries(), &worn, &read(None, None), &settings());
    assert_eq!(scan.outcome, Outcome::Refuse);
    assert_eq!(scan.threshold, 0.9);
}

#[test]
fn a_product_in_two_finishes_is_one_candidate() {
    let mut entries = entries();
    let mut foil = entry("lightning-bolt-sta-42", "STA", "42", BOLT);
    foil.finish = "foil".to_owned();
    entries.push(foil);
    let scan = scan_in(&spec(), &entries, &BOLT, &read(None, None), &settings());
    assert_eq!(scan.outcome, Outcome::Accept);
    let bolts = |candidate: &&riffle_core_api::Candidate| candidate.product_id.contains("bolt");
    assert_eq!(scan.candidates.iter().filter(bolts).count(), 1);
}

#[test]
fn a_fingerprint_of_the_wrong_size_is_a_problem() {
    let scan = scan(&[0; 7], &read(None, None), &settings());
    assert_eq!(scan.outcome, Outcome::Refuse);
    assert_eq!(
        scan.problems[0].code,
        Code::RecognitionFingerprintSize.as_str()
    );
}

#[test]
fn vectors_are_compared_by_their_angle() {
    let spec = IndexSpec {
        metric: "cosine".to_owned(),
        fingerprint_bytes: 4,
        ..spec()
    };
    let vector = |product: &str, vector: [i8; 4]| IndexEntry {
        fingerprint: riffle_core_api::bytes_to_text(&vector.map(|part| part as u8)),
        ..entry(product, "SET", "1", [0; 8])
    };
    let entries = [
        vector("east", [100, 0, 0, 0]),
        vector("north", [0, 100, 0, 0]),
        vector("west", [-100, 0, 0, 0]),
    ];
    let nearly_east = [90_i8, 10, 0, 0].map(|part| part as u8);
    let scan = scan_in(
        &spec,
        &entries,
        &nearly_east,
        &read(None, None),
        &settings(),
    );
    assert_eq!(scan.product_id.as_deref(), Some("east"));
    let expected = 90.0 / (8200.0_f64).sqrt();
    assert!(close(scan.candidates[0].picture, expected));
    let west = scan.candidates.iter().find(|one| one.product_id == "west");
    assert!(west.is_none_or(|west| west.picture == 0.0));
}

proptest! {
    #[test]
    fn the_order_of_an_indexs_entries_does_not_change_a_decision(
        fingerprint in any::<[u8; 8]>(),
        code in proptest::option::of(prop_oneof!["M3C", "C21", "STA", "ONE", "XXX"]),
        order in Just(entries()).prop_shuffle(),
    ) {
        let signals = read(code.as_deref(), None);
        let shuffled = scan_in(&spec(), &order, &fingerprint, &signals, &settings());
        prop_assert_eq!(shuffled, scan(&fingerprint, &signals, &settings()));
    }

    #[test]
    fn an_accepted_card_clears_both_bars_and_a_refused_one_clears_neither(
        fingerprint in any::<[u8; 8]>(),
        near in 0_usize..6,
        bits in 0_u32..40,
    ) {
        // Half the cases start from a picture in the index, so that every outcome is met.
        let entries = entries();
        let stored = riffle_core_api::text_to_bytes(&entries[near].fingerprint).unwrap();
        let fingerprint = if bits < 20 {
            worn(stored.try_into().unwrap(), bits)
        } else {
            fingerprint
        };
        let scan = scan(&fingerprint, &read(None, None), &settings());
        match scan.outcome {
            Outcome::Accept => {
                prop_assert!(scan.score >= scan.threshold);
                prop_assert!(scan.margin >= scan.required_margin);
            }
            Outcome::Ask => prop_assert!(scan.score >= scan.threshold),
            Outcome::Refuse => prop_assert!(scan.score < scan.threshold),
        }
    }
}
