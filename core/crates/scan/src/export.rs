//! The files the scanner writes and reads: `collection.csv` and `scan-trace.csv`, which a
//! tester exports, and the printings file beside a recognition index, with the search tables
//! a device makes of it.
//!
//! Both CSV files follow `core/contracts/scan/collection-csv-v0.md`: RFC 4180 text in UTF-8
//! with no byte-order mark, a field quoted only when it holds a comma, a quote, or a line
//! break, and every record ended by one line feed. CSV text is read back by [`records`],
//! which takes either line ending.

use std::collections::BTreeMap;

use riffle_core_api::{
    Code, FileText, Holding, Lot, Printing, Printings, Problem, ProductPrinting, ScanRecord, Stamp,
    TableRow, Value as Column, to_json,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::collections::{COLLECTION, pitch_colour};
use crate::moment::to_the_second;

const SCAN_TRACE: [&str; 9] = [
    "scan_id",
    "scanned_at",
    "decision",
    "offered",
    "score",
    "method",
    "final",
    "corrected",
    "lot_id",
];

fn file(text: String) -> FileText {
    FileText {
        stamp: Stamp::default(),
        text,
    }
}

/// A field as a record writes it: in double quotes, with each quote doubled, when it holds
/// a comma, a quote, or a line break, and as it is otherwise.
fn field(text: &str) -> String {
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// Records as CSV text: a header, then one line for each record.
fn csv(header: &[&str], records: impl Iterator<Item = Vec<String>>) -> String {
    let header = header.iter().map(|name| (*name).to_owned()).collect();
    let line = |record: Vec<String>| {
        let fields: Vec<String> = record.iter().map(|each| field(each)).collect();
        fields.join(",") + "\n"
    };
    std::iter::once(header).chain(records).map(line).collect()
}

/// One record of CSV text: the line it starts on, counted from one, and its fields.
pub(crate) struct Record {
    pub(crate) line: u32,
    pub(crate) fields: Vec<String>,
}

/// The records of CSV text, each ended by a line feed, a carriage return and line feed, or the
/// end of the text, with a line that holds nothing left out. A record whose quote the text
/// never closes is given as the line it starts on.
///
/// A field is quoted when its first character is a double quote, and a quote doubled inside
/// it is one quote. A quote anywhere else, and anything after a field's closing quote, is
/// read as it is written.
pub(crate) fn records(text: &str) -> Vec<Result<Record, u32>> {
    let mut found = Vec::new();
    let (mut fields, mut field) = (Vec::new(), String::new());
    let (mut line, mut start) = (1, 1);
    let (mut quoted, mut opened) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if !opened && field.is_empty() => (quoted, opened) = (true, true),
            '\n' => {
                line += 1;
                if quoted {
                    field.push(c);
                } else {
                    fields.push(std::mem::take(&mut field));
                    let fields = std::mem::take(&mut fields);
                    if fields != [""] {
                        found.push(Ok(Record {
                            line: start,
                            fields,
                        }));
                    }
                    (start, opened) = (line, false);
                }
            }
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            ',' if !quoted => {
                fields.push(std::mem::take(&mut field));
                opened = false;
            }
            c => field.push(c),
        }
    }
    if quoted {
        found.push(Err(start));
    } else if !(fields.is_empty() && field.is_empty()) {
        fields.push(field);
        found.push(Ok(Record {
            line: start,
            fields,
        }));
    }
    found
}

fn or_empty(text: Option<&String>) -> String {
    text.cloned().unwrap_or_default()
}

/// Yes or no, as both files write it: `yes` or `no`.
fn yes_or_no(value: bool) -> String {
    (if value { "yes" } else { "no" }).to_owned()
}

/// `yes` or `no` read back, and nothing else.
pub(crate) fn from_yes_or_no(text: &str) -> Option<bool> {
    match text {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// A holding as the scan trace writes it:
/// `card_id/set_code/edition/collector_number/art_variation/finish`, a missing part empty.
fn trace_form(holding: &Holding) -> String {
    let printing = &holding.printing;
    [
        or_empty(printing.card_id.as_ref()),
        printing.set_code.clone(),
        or_empty(printing.edition.as_ref()),
        or_empty(printing.collector_number.as_ref()),
        or_empty(printing.art_variation.as_ref()),
        holding.finish.clone(),
    ]
    .join("/")
}

/// `collection.csv`: one row for each lot.
pub fn collection_csv(lots: &[Lot]) -> FileText {
    let row = |lot: &Lot| {
        let (holding, printing) = (&lot.holding, &lot.holding.printing);
        vec![
            lot.id.clone(),
            printing.game.clone(),
            or_empty(printing.card_id.as_ref()),
            printing.name.clone(),
            printing.set_code.clone(),
            or_empty(printing.edition.as_ref()),
            or_empty(printing.collector_number.as_ref()),
            or_empty(printing.art_variation.as_ref()),
            printing
                .pitch
                .map(|pitch| pitch.to_string())
                .unwrap_or_default(),
            or_empty(printing.frame.as_ref()),
            or_empty(printing.border.as_ref()),
            printing.promo.map(yes_or_no).unwrap_or_default(),
            holding.finish.clone(),
            printing.language.clone(),
            holding
                .condition
                .map(|condition| condition.code().to_owned())
                .unwrap_or_default(),
            lot.quantity.to_string(),
            to_the_second(&lot.first_saved),
            to_the_second(&lot.last_changed),
        ]
    };
    file(csv(&COLLECTION.map(|(name, _)| name), lots.iter().map(row)))
}

/// `scan-trace.csv`: one row for each scan, with what the scanner decided before any
/// correction.
pub fn scan_trace_csv(scans: &[ScanRecord]) -> FileText {
    let row = |scan: &ScanRecord| {
        vec![
            scan.id.clone(),
            to_the_second(&scan.scanned_at),
            scan.decision.as_str().to_owned(),
            scan.offered.as_ref().map(trace_form).unwrap_or_default(),
            scan.score
                .map(|score| format!("{score:.2}"))
                .unwrap_or_default(),
            scan.method.clone(),
            scan.saved.as_ref().map(trace_form).unwrap_or_default(),
            yes_or_no(scan.corrected),
            or_empty(scan.lot_id.as_ref()),
        ]
    };
    file(csv(&SCAN_TRACE, scans.iter().map(row)))
}

/// A printing as a printings file lists it: under its product id, with no game, which is
/// the index's.
#[derive(Deserialize)]
struct Listed {
    #[serde(default)]
    item_id: Option<String>,
    #[serde(default)]
    card_id: Option<String>,
    name: String,
    set_code: String,
    #[serde(default)]
    edition: Option<String>,
    #[serde(default)]
    collector_number: Option<String>,
    #[serde(default)]
    art_variation: Option<String>,
    #[serde(default)]
    pitch: Option<u32>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    frame: Option<String>,
    #[serde(default)]
    border: Option<String>,
    #[serde(default)]
    promo: Option<bool>,
}

/// The id a printings file that names no item gives a printing's item: its game, its name,
/// and in a game that prints a pitch its pitch, joined by colons, so Flesh and Blood's red,
/// yellow, and blue cards of one name are three items.
fn item_of(printing: &Printing) -> String {
    let pitch = printing.pitch.map(|pitch| pitch.to_string());
    let parts = [
        Some(printing.game.as_str()),
        Some(&printing.name),
        pitch.as_deref(),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(":")
}

/// Read a printings file, as the platform writes one for a game's recognition index: each
/// product's item, name, and labels, by its id. Every printing takes the game given. A
/// printing whose file names no item is given one of its game, name, and pitch. The normal
/// art, which the platform writes `none`, is read as no art variation, an empty frame or
/// border as none, and a printing with no language is in English.
pub fn read_printings(game: &str, text: &str) -> Printings {
    let named = |label: Option<String>| label.filter(|label| !label.is_empty());
    match serde_json::from_str::<BTreeMap<String, Listed>>(text) {
        Ok(listed) => Printings {
            stamp: Stamp::default(),
            printings: listed
                .into_iter()
                .map(|(product_id, listed)| {
                    let printing = Printing {
                        game: game.to_owned(),
                        card_id: listed.card_id,
                        name: listed.name,
                        set_code: listed.set_code,
                        edition: listed.edition,
                        collector_number: listed.collector_number,
                        art_variation: named(listed.art_variation).filter(|art| art != "none"),
                        pitch: listed.pitch,
                        language: listed.language.unwrap_or_else(|| "en".to_owned()),
                        frame: named(listed.frame),
                        border: named(listed.border),
                        promo: listed.promo,
                    };
                    ProductPrinting {
                        product_id,
                        item_id: listed.item_id.unwrap_or_else(|| item_of(&printing)),
                        printing,
                    }
                })
                .collect(),
            problems: Vec::new(),
        },
        Err(error) => {
            let params = [("detail", error.to_string().into())];
            Printings {
                problems: vec![Problem::new(Code::ScanPrintingsInvalid, "", &params)],
                ..Printings::default()
            }
        }
    }
}

/// Write a printings file: each product's item and printing, by its id, with every key in
/// order, no game, and no field the printing lacks. A product listed twice is written once,
/// as listed last.
pub fn printings_file(printings: &[ProductPrinting]) -> FileText {
    let listed = |each: &ProductPrinting| {
        let printing = &each.printing;
        let mut fields = BTreeMap::from([
            ("item_id", json!(each.item_id)),
            ("name", json!(printing.name)),
            ("set_code", json!(printing.set_code)),
            ("language", json!(printing.language)),
        ]);
        let optional = [
            ("card_id", printing.card_id.as_ref().map(|text| json!(text))),
            ("edition", printing.edition.as_ref().map(|text| json!(text))),
            (
                "collector_number",
                printing.collector_number.as_ref().map(|text| json!(text)),
            ),
            (
                "art_variation",
                printing.art_variation.as_ref().map(|text| json!(text)),
            ),
            ("pitch", printing.pitch.map(|pitch| json!(pitch))),
            ("frame", printing.frame.as_ref().map(|text| json!(text))),
            ("border", printing.border.as_ref().map(|text| json!(text))),
            ("promo", printing.promo.map(|promo| json!(promo))),
        ];
        fields.extend(
            optional
                .into_iter()
                .filter_map(|(key, value)| Some((key, value?))),
        );
        fields
    };
    let products: BTreeMap<&str, BTreeMap<&str, Value>> = printings
        .iter()
        .map(|each| (each.product_id.as_str(), listed(each)))
        .collect();
    file(to_json(&products))
}

/// The rows of a release's three search tables that a game's printings make, as a device
/// that holds only a printings file searches and matches against: an item for each item the
/// printings name, by the name of its first printing in English, or else of its first, each
/// one a card that can be collected; a printing for each, with its set, number, language,
/// the labels that tell it from others of that number, and its frame, border, and promo
/// where it has them; and every other name an item is
/// printed under, and the name of each item printed at a pitch with the pitch's colour, by
/// which a line that gives a pitch and no set is matched.
pub fn search_tables(
    game: &str,
    printings: &[ProductPrinting],
) -> (Vec<TableRow>, Vec<TableRow>, Vec<TableRow>) {
    let text = |value: &str| Column::Text(value.to_owned());
    let row = |columns: Vec<(&str, Option<Column>)>| TableRow {
        columns: (columns.into_iter())
            .filter_map(|(name, value)| Some((name.to_owned(), value?)))
            .collect(),
    };
    let mut items: BTreeMap<&str, &Printing> = BTreeMap::new();
    for each in printings {
        let kept = items.entry(&each.item_id).or_insert(&each.printing);
        if kept.language != "en" && each.printing.language == "en" {
            *kept = &each.printing;
        }
    }
    let mut other_names: Vec<(&str, &str)> = (printings.iter())
        .filter(|each| each.printing.name != items[each.item_id.as_str()].name)
        .map(|each| (each.item_id.as_str(), each.printing.name.as_str()))
        .collect();
    other_names.sort_unstable();
    other_names.dedup();
    let other_name_rows = other_names.into_iter().map(|(item, name)| {
        row(vec![
            ("game_id", Some(text(game))),
            ("item_id", Some(text(item))),
            ("name", Some(text(name))),
        ])
    });
    let item_rows = (items.iter()).map(|(item, printing)| {
        row(vec![
            ("game_id", Some(text(game))),
            ("item_id", Some(text(item))),
            ("name", Some(text(&printing.name))),
            ("collectible", Some(Column::Boolean(true))),
        ])
    });
    let pitched = items.iter().filter_map(|(item, printing)| {
        let colour = printing.pitch.and_then(pitch_colour)?;
        Some(row(vec![
            ("game_id", Some(text(game))),
            ("item_id", Some(text(item))),
            ("name", Some(text(&printing.name))),
            ("qualifier", Some(Column::Text(colour))),
        ]))
    });
    let printing_rows = printings.iter().map(|each| {
        let printing = &each.printing;
        let labelled = |label: &Option<String>| label.as_deref().map(text);
        row(vec![
            ("game_id", Some(text(game))),
            ("item_id", Some(text(&each.item_id))),
            ("product_id", Some(text(&each.product_id))),
            ("set", Some(text(&printing.set_code))),
            (
                "number",
                Some(text(
                    printing.collector_number.as_deref().unwrap_or_default(),
                )),
            ),
            ("lang", Some(text(&printing.language))),
            ("card_id", labelled(&printing.card_id)),
            ("edition", labelled(&printing.edition)),
            ("art_variation", labelled(&printing.art_variation)),
            (
                "pitch",
                printing
                    .pitch
                    .map(|pitch| Column::Integer(i64::from(pitch))),
            ),
            ("frame", labelled(&printing.frame)),
            ("border", labelled(&printing.border)),
            ("promo", printing.promo.map(Column::Boolean)),
        ])
    });
    let names = other_name_rows.chain(pitched).collect();
    (item_rows.collect(), printing_rows.collect(), names)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each record as its line and fields, or the line of a quote never closed.
    fn read(text: &str) -> Vec<Result<(u32, Vec<String>), u32>> {
        let record = |record: Record| (record.line, record.fields);
        records(text)
            .into_iter()
            .map(|each| each.map(record))
            .collect()
    }

    fn at(line: u32, fields: &[&str]) -> Result<(u32, Vec<String>), u32> {
        Ok((
            line,
            fields.iter().map(|field| (*field).to_owned()).collect(),
        ))
    }

    #[test]
    fn a_record_ends_at_either_line_ending_or_the_end_and_a_blank_line_is_none() {
        assert_eq!(
            read("a,b\r\nc,\n\nd"),
            [at(1, &["a", "b"]), at(2, &["c", ""]), at(4, &["d"])]
        );
        assert_eq!(read(""), []);
    }

    #[test]
    fn a_quoted_field_holds_commas_quotes_and_line_breaks() {
        assert_eq!(
            read("\"Say \"\"hi\"\", then\nleave\",\"\"\nnext,\"\"\"\""),
            [
                at(1, &["Say \"hi\", then\nleave", ""]),
                at(3, &["next", "\""])
            ]
        );
        assert_eq!(read("a\"b,\"c\"d"), [at(1, &["a\"b", "cd"])]);
    }

    #[test]
    fn a_quote_never_closed_is_the_line_its_record_starts_on() {
        assert_eq!(read("a,b\n\"open,\nstill\n"), [at(1, &["a", "b"]), Err(2)]);
    }

    #[test]
    fn what_the_writer_writes_the_reader_reads() {
        let written = [
            vec!["plain".to_owned(), String::new()],
            vec!["Say \"hi\", then\r\nleave".to_owned(), "x".to_owned()],
        ];
        let text = csv(&["one", "two"], written.clone().into_iter());
        let read: Vec<Vec<String>> = records(&text)
            .into_iter()
            .skip(1)
            .map(|record| record.unwrap().fields)
            .collect();
        assert_eq!(read, written);
    }
}
