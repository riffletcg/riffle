//! A small index for the tests: a handful of printings with eight-byte fingerprints that
//! are compared bit by bit.
//!
//! Each test file uses its own part of this module.

#![allow(dead_code)]

use riffle_core_api::{IndexEntry, IndexSpec, ScanMode, ScanSettings, Signals, bytes_to_text};

/// The fingerprints of the pictures in the index. Each differs from every other in at
/// least a quarter of its bits, except the two printings that share a picture.
pub const RING: [u8; 8] = [0x00; 8];
pub const BOLT: [u8; 8] = [0xff; 8];
pub const LOTUS: [u8; 8] = [0x0f; 8];
pub const TWIN: [u8; 8] = [0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x37];
pub const OTHER_TWIN: [u8; 8] = [0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x3b];

/// A fingerprint with some of its first bits turned over, as a photograph's would be.
pub fn worn(fingerprint: [u8; 8], bits: u32) -> [u8; 8] {
    (u64::from_le_bytes(fingerprint) ^ ((1_u64 << bits) - 1)).to_le_bytes()
}

pub fn spec() -> IndexSpec {
    IndexSpec {
        game: "mtg".to_owned(),
        release: Some("fixture".to_owned()),
        model_version: "bits-1".to_owned(),
        metric: "hamming".to_owned(),
        fingerprint_bytes: 8,
        threshold: 0.8,
        margin: 0.1,
        picture_weight: 0.6,
        code_weight: 0.2,
        number_weight: 0.15,
        language_weight: 0.05,
        code_vetoes: true,
    }
}

pub fn entry(product: &str, code: &str, number: &str, fingerprint: [u8; 8]) -> IndexEntry {
    IndexEntry {
        product_id: product.to_owned(),
        illustration_id: Some(format!("art-{}", bytes_to_text(&fingerprint[..2]))),
        finish: "nonfoil".to_owned(),
        printed_code: Some(code.to_owned()),
        printed_number: Some(number.to_owned()),
        lang: "en".to_owned(),
        fingerprint: bytes_to_text(&fingerprint),
    }
}

pub fn entries() -> Vec<IndexEntry> {
    vec![
        entry("sol-ring-m3c-283", "M3C", "283", RING),
        entry("sol-ring-c21-263", "C21", "263", RING),
        entry("lightning-bolt-sta-42", "STA", "42", BOLT),
        entry("black-lotus-lea-232", "LEA", "232", LOTUS),
        entry("twin-one", "ONE", "7", TWIN),
        entry("twin-two", "TWO", "7", OTHER_TWIN),
    ]
}

pub fn read(code: Option<&str>, number: Option<&str>) -> Signals {
    Signals {
        code: code.map(str::to_owned),
        number: number.map(str::to_owned),
        language: None,
    }
}

pub fn settings() -> ScanSettings {
    ScanSettings {
        mode: ScanMode::Ask,
        set_lock: None,
        language_lock: None,
        candidates: 3,
    }
}
