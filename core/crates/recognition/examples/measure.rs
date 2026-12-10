//! Measure an index's size, the time to load it, and the time of one scan, at several
//! catalog sizes and fingerprint widths. The crate's README holds the numbers.
//!
//! ```text
//! cargo run --release -p riffle-core-recognition --example measure
//! ```

use std::time::Instant;

use riffle_core_api::{IndexEntry, IndexSpec, ScanMode, ScanSettings, Signals, bytes_to_text};
use riffle_core_recognition::decide;
use riffle_core_recognition::index::{Index, Layout, build};

/// A small generator with a fixed seed, so that every run measures the same index.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "the low byte of each random number is wanted"
    )]
    fn bytes(&mut self, length: usize) -> Vec<u8> {
        (0..length).map(|_| self.next() as u8).collect()
    }
}

fn catalog(random: &mut Random, size: usize, width: usize) -> Vec<IndexEntry> {
    let entry = |number: usize| IndexEntry {
        product_id: format!("00000000-0000-7000-8000-{number:012x}"),
        illustration_id: Some(format!("00000000-0000-7000-9000-{:012x}", number / 2)),
        finish: if number.is_multiple_of(3) {
            "foil"
        } else {
            "nonfoil"
        }
        .to_owned(),
        printed_code: Some(format!("S{:03}", number / 300)),
        printed_number: Some((number % 300 + 1).to_string()),
        lang: "en".to_owned(),
        fingerprint: bytes_to_text(&random.bytes(width)),
    };
    (0..size).map(entry).collect()
}

fn main() {
    let settings = ScanSettings {
        mode: ScanMode::Ask,
        set_lock: None,
        language_lock: None,
        candidates: 5,
    };
    println!("| Entries | Fingerprint | Compared by | File | Load | One scan |");
    println!("| ---: | ---: | --- | ---: | ---: | ---: |");
    for (metric, width) in [
        ("hamming", 8),
        ("hamming", 32),
        ("cosine", 128),
        ("cosine", 256),
    ] {
        for size in [10_000, 30_000, 100_000, 300_000] {
            let mut random = Random(0x9e37_79b9_7f4a_7c15);
            let spec = IndexSpec {
                game: "measure".to_owned(),
                release: None,
                model_version: "measure".to_owned(),
                metric: metric.to_owned(),
                fingerprint_bytes: u32::try_from(width).unwrap(),
                threshold: 0.8,
                margin: 0.1,
                picture_weight: 0.6,
                code_weight: 0.2,
                number_weight: 0.15,
                language_weight: 0.05,
                code_vetoes: true,
            };
            let bytes = build(&spec, &catalog(&mut random, size, width)).expect("an index");

            let started = Instant::now();
            let layout = Layout::read(&bytes).expect("a layout");
            let load = started.elapsed();
            let index = Index::new(&bytes, &layout);

            // Each scan reads a code and a number, so the whole rule runs for every entry.
            let scans = 50;
            let started = Instant::now();
            for scan in 0..scans {
                let signals = Signals {
                    code: Some(format!("S{:03}", scan % 30)),
                    number: Some((scan + 1).to_string()),
                    language: None,
                };
                let fingerprint = random.bytes(width);
                std::hint::black_box(decide(&index, &fingerprint, &signals, &settings));
            }
            let scan = started.elapsed() / scans;
            println!(
                "| {size} | {width} bytes | {metric} | {:.1} MB | {:.1} ms | {:.2} ms |",
                bytes.len() as f64 / 1e6,
                load.as_secs_f64() * 1e3,
                scan.as_secs_f64() * 1e3,
            );
        }
    }
}
