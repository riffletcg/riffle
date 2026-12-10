//! The parser's part of a behaviours release: a catalog's faces in, one document to an item
//! out.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use riffle_engine_parser::{Card, released};
use serde::Deserialize;

/// One side of a catalog item, as a row of the catalog's `faces` table.
#[derive(Deserialize)]
struct Face {
    item_id: String,
    #[serde(default)]
    face: i16,
    #[serde(flatten)]
    card: Card,
}

/// Read faces, one JSON object to a line, and write each item's document and the lines of
/// its text not read, one JSON object to a line, in the order of the items' ids.
pub fn run(input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    let mut items: BTreeMap<String, Vec<Face>> = BTreeMap::new();
    for (number, line) in (1..).zip(input.lines()) {
        let line = line.map_err(|error| error.to_string())?;
        if !line.trim().is_empty() {
            let face: Face =
                serde_json::from_str(&line).map_err(|error| format!("line {number}: {error}"))?;
            items.entry(face.item_id.clone()).or_default().push(face);
        }
    }
    for (item_id, mut faces) in items {
        faces.sort_by_key(|face| face.face);
        let written = serde_json::to_string(&released(&whole(faces), &item_id))
            .map_err(|error| error.to_string())?;
        writeln!(output, "{written}").map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// The card an item's faces make, named and typed as it is printed: a card of more than one
/// face joins its faces' names and type lines with `//`, which the parser does not read.
fn whole(faces: Vec<Face>) -> Card {
    let joined = |part: fn(&Card) -> &str| -> String {
        let parts: Vec<&str> = faces.iter().map(|face| part(&face.card)).collect();
        parts.join(" // ")
    };
    let (name, type_line) = (joined(|card| &card.name), joined(|card| &card.type_line));
    let front = faces.into_iter().next().map(|face| face.card);
    Card {
        name,
        type_line,
        ..front.unwrap_or_default()
    }
}
