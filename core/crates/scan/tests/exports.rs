//! The exported files are the contract's fixtures, byte for byte.
//!
//! The lots and scans the fixtures are written from are the inputs of the contract's
//! vectors, which every binding also runs.

use std::fs;
use std::path::{Path, PathBuf};

use riffle_core_api::{Holding, Lot, Printing, TableRow, Value as Cell, from_json};
use riffle_core_lists::Resolver;
use serde_json::Value;

fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/scan")
}

fn typed<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    from_json(&value.to_string()).unwrap()
}

#[test]
fn each_file_with_a_fixture_is_the_fixture_byte_for_byte() {
    let vectors = fs::read_to_string(contracts().join("vectors.jsonl")).unwrap();
    let mut compared = 0;
    for vector in vectors
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
    {
        if let Some(fixture) = vector["fixture"].as_str() {
            let written = match vector["function"].as_str().unwrap() {
                "collection_csv" => {
                    riffle_core_scan::collection_csv(&typed::<Vec<_>>(&vector["lots"]))
                }
                "scan_trace_csv" => {
                    riffle_core_scan::scan_trace_csv(&typed::<Vec<_>>(&vector["scans"]))
                }
                function => panic!("no file is written by {function}"),
            };
            let expected = fs::read(contracts().join(fixture)).unwrap();
            assert_eq!(written.text.as_bytes(), expected, "{}", vector["name"]);
            compared += 1;
        }
    }
    assert_eq!(compared, 2, "both files are held to their fixtures");
}

#[test]
fn a_printings_file_reads_back_as_it_was_written() {
    let read = riffle_core_scan::read_printings(
        "fab",
        r#"{"B": {"name": "Two", "set_code": "BBB", "pitch": 2, "art_variation": "alt"}, "A": {"name": "One", "set_code": "AAA", "language": "fr"}}"#,
    );
    assert!(read.problems.is_empty());
    let written = riffle_core_scan::printings_file(&read.printings);
    assert_eq!(
        written.text,
        r#"{"A":{"item_id":"fab:One","language":"fr","name":"One","set_code":"AAA"},"B":{"art_variation":"alt","item_id":"fab:Two:2","language":"en","name":"Two","pitch":2,"set_code":"BBB"}}"#
    );
    assert_eq!(riffle_core_scan::read_printings("fab", &written.text), read);
}

#[test]
fn collection_csv_reads_back_as_the_lots_it_was_written_from() {
    let vectors = fs::read_to_string(contracts().join("vectors.jsonl")).unwrap();
    let first: Value = serde_json::from_str(vectors.lines().next().unwrap()).unwrap();
    let lots: Vec<Lot> = typed(&first["lots"]);
    let text = fs::read_to_string(contracts().join("fixtures/collection-v0.csv")).unwrap();
    let read = riffle_core_scan::read_collection(&text, None);
    assert_eq!(read.layout.as_deref(), Some("collection_csv"));
    assert!(read.problems.is_empty(), "{:?}", read.problems);
    let written = riffle_core_scan::collection_csv(&lots).text;
    for (row, lot) in read.rows.iter().zip(&lots) {
        assert_eq!(
            (&row.holding, row.quantity, row.lot_id.as_ref()),
            (&lot.holding, lot.quantity, Some(&lot.id))
        );
        let first_saved = row.first_saved.as_deref().unwrap();
        assert!(
            written.contains(first_saved),
            "{first_saved} is written as it was read"
        );
    }
    assert_eq!(read.rows.len(), lots.len());
}

#[test]
fn a_flesh_and_blood_collection_written_from_the_search_printings_reads_back_to_each_product() {
    let row = |columns: &[(&str, &str)]| TableRow {
        columns: (columns.iter())
            .filter(|(_, value)| !value.is_empty())
            .map(|(column, value)| ((*column).to_owned(), Cell::Text((*value).to_owned())))
            .collect(),
    };
    let items = [row(&[
        ("game_id", "fab"),
        ("item_id", "snatch-red"),
        ("name", "Snatch"),
    ])];
    let printing = |edition: &str, art: &str| {
        let product_id = format!(
            "WTR167:{edition}:{}:en",
            if art.is_empty() { "none" } else { art }
        );
        row(&[
            ("game_id", "fab"),
            ("item_id", "snatch-red"),
            ("product_id", &product_id),
            ("set", "WTR"),
            ("number", "WTR167"),
            ("card_id", "WTR167"),
            ("edition", edition),
            ("art_variation", art),
        ])
    };
    let printings = [
        printing("alpha", ""),
        printing("unlimited", ""),
        printing("unlimited", "extended_art"),
        printing("alpha", "extended_art"),
    ];
    let dataset = riffle_core_query::search_dataset("fab", None, &items, &printings, &[]);

    let saved = "2026-12-01T19:02:11Z".to_owned();
    let lots: Vec<Lot> = (dataset.products.iter().enumerate())
        .map(|(at, product)| Lot {
            id: format!("0192f3a0-7c1e-7a10-8000-{at:012}"),
            holding: Holding {
                printing: Printing {
                    game: "fab".to_owned(),
                    card_id: product.card_id.clone(),
                    name: "Snatch".to_owned(),
                    set_code: product.set_code.clone(),
                    edition: product.edition.clone(),
                    collector_number: Some(product.collector_number.clone()),
                    art_variation: product.art_variation.clone(),
                    pitch: Some(1),
                    language: "en".to_owned(),
                    frame: None,
                    border: None,
                    promo: None,
                },
                finish: "normal".to_owned(),
                condition: None,
            },
            quantity: 1,
            first_saved: saved.clone(),
            last_changed: saved.clone(),
            newest_scan: None,
        })
        .collect();
    let text = riffle_core_scan::collection_csv(&lots).text;
    let read = riffle_core_scan::read_collection(&text, None);
    assert!(read.problems.is_empty(), "{:?}", read.problems);
    let resolver = Resolver::new(&dataset.names, &dataset.products);
    let matched = riffle_core_scan::match_collection(&read, "fab", &resolver, None);
    assert!(matched.problems.is_empty(), "{:?}", matched.problems);
    let matched: Vec<Option<&str>> = (matched.entries.iter())
        .map(|each| each.product_id.as_deref())
        .collect();
    let written: Vec<Option<&str>> = (dataset.products.iter())
        .map(|each| Some(each.product_id.as_str()))
        .collect();
    assert_eq!(matched, written);
}
