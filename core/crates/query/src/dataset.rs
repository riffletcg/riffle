//! A game's search dataset, joined into what the core searches and matches lists against.
//!
//! The dataset is three tables: `search_items`, one row an item; `search_printings`, one
//! row a printing, naming its item; and `search_names`, every other name an item goes by,
//! such as a face's or one printed in another language. Each holds every game's rows,
//! named by `game_id`. A host reads the tables however its platform reads them and gives
//! their rows here, so every host joins them the same way.

use std::collections::{HashMap, HashSet};

use riffle_core_api::{NameRow, ProductRow, Row, SearchDataset, Stamp, TableRow, Value};

/// The columns that say what a row is, rather than anything a search asks about.
const KEPT_APART: [&str; 6] = [
    "item_id",
    "product_id",
    "game_id",
    "collectible",
    "illustration_id",
    "updated_at",
];

/// Join a game's rows of the three tables of a release's search dataset.
///
/// Each printing of an item in the tables becomes a row named by its product, with its
/// item's columns and its own, its own where both have one, less the columns kept apart.
/// The row's `name` is every name the item goes by, its own first, so a search finds a
/// card by a face's name or by a name printed in another language. An item is collectible
/// when its `collectible` column is true.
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
    let mut known_as: HashMap<&str, Vec<String>> = HashMap::new();
    for (id, item) in &items {
        let name = text(item, "name").unwrap_or_default();
        known_as.entry(id).or_default().push(name.clone());
        dataset.names.push(NameRow {
            item_id: id.clone(),
            name,
            qualifier: None,
        });
    }
    for row in of_game(names, game) {
        let named = (text(row, "item_id"), text(row, "name"));
        if let (Some(id), Some(name)) = named
            && let Some((id, _)) = by_id.get_key_value(id.as_str())
        {
            known_as.entry(id).or_default().push(name.clone());
            dataset.names.push(NameRow {
                item_id: (*id).to_owned(),
                name,
                qualifier: text(row, "qualifier").filter(|qualifier| !qualifier.is_empty()),
            });
        }
    }

    for printing in of_game(printings, game) {
        let ids = (text(printing, "item_id"), text(printing, "product_id"));
        if let (Some(item_id), Some(product_id)) = ids
            && let Some(item) = by_id.get(item_id.as_str())
        {
            let mut fields: HashMap<String, Value> = HashMap::new();
            for (column, value) in item.columns.iter().chain(&printing.columns) {
                if !KEPT_APART.contains(&column.as_str()) {
                    fields.insert(column.clone(), value.clone());
                }
            }
            let mut seen = HashSet::new();
            let mut every_name = known_as[item_id.as_str()].clone();
            every_name.retain(|name| seen.insert(name.clone()));
            fields.insert("name".to_owned(), Value::Texts(every_name));
            dataset.products.push(ProductRow {
                product_id: product_id.clone(),
                item_id,
                set_code: text(printing, "set").unwrap_or_default().to_uppercase(),
                collector_number: text(printing, "number").unwrap_or_default(),
                external_ids: Vec::new(),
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
    match row.columns.get(column)? {
        Value::Text(text) => Some(text.clone()),
        Value::Integer(number) => Some(number.to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Boolean(_) | Value::Texts(_) | Value::Map(_) => None,
    }
}
