//! A game's search dataset, joined into what the core searches and matches lists against.
//!
//! The dataset is three tables: `search_items`, one row an item; `search_printings`, one
//! row a printing, naming its item; and `search_names`, every other name an item goes by,
//! such as a face's or one printed in another language. Each holds every game's rows,
//! named by `game_id`. A host reads the tables however its platform reads them and gives
//! their rows here, so every host joins them the same way.

use std::collections::HashMap;

use riffle_core_api::{NameRow, ProductRow, Row, SearchDataset, Stamp, TableRow, Value};

/// The columns that say what a row is, rather than anything a search asks about. A printing's
/// card id, edition, and art variation name the product a list line is pinned to; they are
/// kept out of the fields too, where the search alias `edition` already means the set.
const KEPT_APART: [&str; 9] = [
    "item_id",
    "product_id",
    "game_id",
    "collectible",
    "illustration_id",
    "updated_at",
    "card_id",
    "edition",
    "art_variation",
];

/// Join a game's rows of the three tables of a release's search dataset.
///
/// Each printing of an item in the tables becomes a row named by its product, with its
/// item's columns and its own, its own where both have one, less the columns kept apart.
/// The row's `name` is every name the item goes by, its own first, so a search finds a
/// card by a face's name or by a name printed in another language. Each printing is also a
/// product, by its set and number and, where it has them, its card id, edition, and art
/// variation, with the frame, border, and promo that describe it where the release carries
/// them, and the pitch its printing or its item gives. An item is collectible when its
/// `collectible` column is true.
pub fn search_dataset(
    game: &str,
    release: Option<String>,
    items: &[TableRow],
    printings: &[TableRow],
    names: &[TableRow],
) -> SearchDataset {
    let items: Vec<(String, &TableRow)> = of_game(items, game)
        .filter_map(|item| Some((text(item, "item_id")?, item)))
        .collect();
    let by_id: HashMap<&str, &TableRow> = items
        .iter()
        .map(|(id, item)| (id.as_str(), *item))
        .collect();

    let mut dataset = SearchDataset {
        stamp: Stamp::new(release),
        rows: Vec::new(),
        names: Vec::new(),
        products: Vec::new(),
        collectible: items
            .iter()
            .filter(|(_, item)| item.columns.get("collectible") == Some(&Value::Boolean(true)))
            .map(|(id, _)| id.clone())
            .collect(),
    };
    for (id, item) in &items {
        dataset.names.push(NameRow {
            item_id: id.clone(),
            name: text(item, "name").unwrap_or_default(),
            qualifier: None,
        });
    }
    for row in of_game(names, game) {
        let named = (text(row, "item_id"), text(row, "name"));
        if let (Some(id), Some(name)) = named
            && by_id.contains_key(id.as_str())
        {
            dataset.names.push(NameRow {
                item_id: id,
                name,
                qualifier: text(row, "qualifier").filter(|qualifier| !qualifier.is_empty()),
            });
        }
    }
    // Every name an item goes by, each once, its own first.
    let mut known_as: HashMap<&str, Vec<String>> = HashMap::new();
    for row in &dataset.names {
        let known = known_as.entry(&row.item_id).or_default();
        if !known.contains(&row.name) {
            known.push(row.name.clone());
        }
    }

    for printing in of_game(printings, game) {
        let ids = (text(printing, "item_id"), text(printing, "product_id"));
        if let (Some(item_id), Some(product_id)) = ids
            && let Some(item) = by_id.get(item_id.as_str())
        {
            let mut fields = HashMap::new();
            for (column, value) in item.columns.iter().chain(&printing.columns) {
                if !KEPT_APART.contains(&column.as_str()) {
                    fields.insert(column.clone(), value.clone());
                }
            }
            let every_name = known_as[item_id.as_str()].clone();
            fields.insert("name".to_owned(), Value::Texts(every_name));
            let named = |column| text(printing, column).filter(|value| !value.is_empty());
            dataset.products.push(ProductRow {
                product_id: product_id.clone(),
                item_id,
                set_code: text(printing, "set").unwrap_or_default().to_uppercase(),
                collector_number: text(printing, "number").unwrap_or_default(),
                external_ids: Vec::new(),
                card_id: named("card_id"),
                edition: named("edition"),
                art_variation: named("art_variation"),
                frame: named("frame"),
                border: named("border"),
                promo: match printing.columns.get("promo") {
                    Some(Value::Boolean(promo)) => Some(*promo),
                    _ => None,
                },
                pitch: (fields.get("pitch").and_then(Value::as_text))
                    .and_then(|pitch| pitch.parse().ok())
                    .filter(|pitch| (1..=3).contains(pitch)),
            });
            dataset.rows.push(Row {
                id: product_id,
                fields,
            });
        }
    }
    dataset
}

/// The rows of a table that are of a game.
fn of_game<'a>(rows: &'a [TableRow], game: &str) -> impl Iterator<Item = &'a TableRow> {
    rows.iter()
        .filter(move |row| text(row, "game_id").as_deref() == Some(game))
}

/// A column's value as text, when it has one that is text or a number.
fn text(row: &TableRow, column: &str) -> Option<String> {
    row.columns.get(column)?.as_text()
}
