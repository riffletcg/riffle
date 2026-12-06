//! The index file: what is written reads back, and a damaged file is refused, not trusted.

mod common;

use common::{BOLT, entries, entry, read, settings, spec};
use proptest::prelude::*;
use riffle_core_api::{Code, IndexSpec, Outcome, bytes_to_text};
use riffle_core_recognition::index::{Index, Layout, build};
use riffle_core_recognition::{load, open, recognize, unload};

fn built() -> Vec<u8> {
    build(&spec(), &entries()).expect("the index is written")
}

#[test]
fn an_index_reads_back_what_was_written() {
    let bytes = built();
    let layout = Layout::read(&bytes).expect("the index is read");
    let index = Index::new(&bytes, &layout);
    assert_eq!(index.len(), 6);
    assert_eq!(index.width(), 8);
    assert_eq!(index.metadata().game, "mtg");
    assert_eq!(&index.fingerprints()[16..24], &BOLT);
    let bolt = index.entry(2);
    assert_eq!(index.string(bolt.product), "lightning-bolt-sta-42");
    assert_eq!(index.string(bolt.code), "STA");
    assert_eq!(index.string(bolt.number), "42");
    assert_eq!(index.string(bolt.language), "en");
    assert_eq!(index.find("STA"), Some(bolt.code));
    assert_eq!(index.find("nothing"), None);
}

#[test]
fn writing_an_index_twice_gives_the_same_bytes() {
    assert_eq!(built(), built());
}

#[test]
fn printed_text_is_folded_as_it_is_written_and_as_it_is_read() {
    let mut printed = entry("odd", " sta ", "007", BOLT);
    printed.lang = "EN".to_owned();
    let bytes = build(&spec(), &[printed]).unwrap();
    let layout = Layout::read(&bytes).unwrap();
    let index = Index::new(&bytes, &layout);
    let entry = index.entry(0);
    assert_eq!(index.string(entry.code), "STA");
    assert_eq!(index.string(entry.number), "7");
    assert_eq!(index.string(entry.language), "en");
}

#[test]
fn an_absent_field_reads_back_as_absent() {
    let mut bare = entry("bare", "STA", "1", BOLT);
    (bare.illustration_id, bare.printed_code, bare.printed_number) = (None, None, None);
    let bytes = build(&spec(), &[bare]).unwrap();
    let layout = Layout::read(&bytes).unwrap();
    let index = Index::new(&bytes, &layout);
    let entry = index.entry(0);
    assert_eq!(index.optional(entry.illustration), None);
    assert_eq!(index.optional(entry.code), None);
    assert_eq!(index.optional(entry.number), None);
}

#[test]
fn an_index_no_scan_could_be_decided_by_is_not_written() {
    let what = |spec: IndexSpec| {
        let problem = build(&spec, &entries()).expect_err("the index is refused");
        assert_eq!(problem.code, Code::RecognitionIndexInvalid.as_str());
        problem.params["what"].clone()
    };
    let metric = IndexSpec {
        metric: "euclid".to_owned(),
        ..spec()
    };
    assert_eq!(what(metric), "metric".into());
    let threshold = IndexSpec {
        threshold: 1.5,
        ..spec()
    };
    assert_eq!(what(threshold), "metadata".into());
    let weightless = IndexSpec {
        picture_weight: 0.0,
        ..spec()
    };
    assert_eq!(what(weightless), "metadata".into());
    let wide = IndexSpec {
        fingerprint_bytes: 16,
        ..spec()
    };
    assert_eq!(what(wide), "fingerprint".into());
}

#[test]
fn a_file_cut_short_anywhere_is_refused() {
    let bytes = built();
    for length in 0..bytes.len() {
        let problem = Layout::read(&bytes[..length]).expect_err("a cut file is refused");
        assert_eq!(
            problem.code,
            Code::RecognitionIndexInvalid.as_str(),
            "at {length}"
        );
    }
}

#[test]
fn a_file_from_a_newer_format_asks_for_an_update() {
    let mut bytes = built();
    bytes[8] = 2;
    let problem = Layout::read(&bytes).expect_err("a newer file is refused");
    assert_eq!(problem.code, Code::UpdateRequired.as_str());
    assert_eq!(problem.params["what"], "index".into());
}

#[test]
fn a_loaded_index_is_scanned_by_name_until_it_is_unloaded() {
    let info = load("index-test-held", built());
    assert_eq!(
        (info.entries, info.fingerprint_bytes, info.metric.as_deref()),
        (6, 8, Some("hamming"))
    );
    assert_eq!(info.stamp.release.as_deref(), Some("fixture"));
    let fingerprint = bytes_to_text(&BOLT);
    let scan = recognize(
        "index-test-held",
        &fingerprint,
        &read(None, None),
        &settings(),
    );
    assert_eq!(scan.outcome, Outcome::Accept);

    assert!(unload("index-test-held"));
    assert!(!unload("index-test-held"));
    let scan = recognize(
        "index-test-held",
        &fingerprint,
        &read(None, None),
        &settings(),
    );
    assert_eq!(
        scan.problems[0].code,
        Code::RecognitionIndexMissing.as_str()
    );
}

#[test]
fn an_index_file_is_scanned_where_it_lies() {
    let folder = std::env::temp_dir().join(format!("riffle-index-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("mtg.index");
    std::fs::write(&path, built()).unwrap();

    let info = open("index-test-mapped", path.to_str().unwrap());
    assert!(info.problems.is_empty(), "{:?}", info.problems);
    let scan = recognize(
        "index-test-mapped",
        &bytes_to_text(&BOLT),
        &read(None, None),
        &settings(),
    );
    assert_eq!(scan.product_id.as_deref(), Some("lightning-bolt-sta-42"));
    unload("index-test-mapped");

    let missing = open("index-test-mapped", folder.join("none").to_str().unwrap());
    assert_eq!(
        missing.problems[0].code,
        Code::RecognitionIndexInvalid.as_str()
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

proptest! {
    #[test]
    fn any_bytes_are_read_or_refused_and_never_trusted(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = Layout::read(&bytes);
    }

    #[test]
    fn a_file_with_any_byte_changed_is_refused_or_still_safe_to_scan(
        at in any::<proptest::sample::Index>(),
        byte in any::<u8>(),
        fingerprint in any::<[u8; 8]>(),
    ) {
        let mut bytes = built();
        let at = at.index(bytes.len());
        bytes[at] = byte;
        if let Ok(layout) = Layout::read(&bytes) {
            let index = Index::new(&bytes, &layout);
            let scan = riffle_core_recognition::decide(&index, &fingerprint, &read(None, None), &settings());
            for candidate in &scan.candidates {
                prop_assert!((0.0..=1.0).contains(&candidate.picture));
            }
        }
    }
}
