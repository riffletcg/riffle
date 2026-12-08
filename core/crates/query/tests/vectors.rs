//! The query contract's vectors, asked of one index of each game's fixture built once, give
//! their ids and the name they ask for, and the index puts their items in the order
//! [`order`] gives the same items by their names. An index built from a joined dataset gives
//! that dataset back.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use riffle_core_api::{NameRow, NamedItem, ProductRow, Row, SearchDataset, Stamp, TableRow};
use riffle_core_query::{SearchIndex, order, search_dataset};
use serde_json::Value;

fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts")
}

/// A game's fixture release, or none for a game without a fixture.
fn fixture(game: &str) -> (Vec<Row>, Vec<NameRow>, Vec<ProductRow>) {
    let Ok(fixture) = fs::read_to_string(contracts().join(format!("fixtures/{game}.json"))) else {
        return Default::default();
    };
    let fixture: Value = serde_json::from_str(&fixture).unwrap();
    let read = |key: &str| fixture[key].clone();
    (
        serde_json::from_value(read("rows")).unwrap(),
        serde_json::from_value(read("names")).unwrap(),
        serde_json::from_value(read("products")).unwrap(),
    )
}

#[test]
fn every_search_vector_is_answered_by_an_index_built_once() {
    let vectors = fs::read_to_string(contracts().join("query/vectors.jsonl")).unwrap();
    let mut indexes: HashMap<String, (SearchIndex, Vec<NameRow>, Vec<ProductRow>)> = HashMap::new();
    for line in vectors.lines() {
        let vector: Value = serde_json::from_str(line).unwrap();
        let game = vector["game"].as_str().unwrap();
        let (index, names, products) = indexes.entry(game.to_owned()).or_insert_with(|| {
            let (rows, names, products) = fixture(game);
            let dataset = SearchDataset {
                stamp: Stamp::new(None),
                rows,
                names: names.clone(),
                products: products.clone(),
                collectible: Vec::new(),
            };
            let index = SearchIndex::new(game, dataset);
            (index, names, products)
        });
        let matched = index.search(vector["query"].as_str().unwrap());
        let name = &vector["name"];
        let expected = &vector["expected"];
        assert_eq!(Value::from(matched.ids.clone()), expected["ids"], "{name}");
        assert_eq!(
            matched.asked.as_deref(),
            expected["asked"].as_str(),
            "{name}"
        );

        let mut items: Vec<NamedItem> = Vec::new();
        for id in &matched.ids {
            let item = products.iter().find(|product| &product.product_id == id);
            let item = item.map_or(id, |product| &product.item_id);
            let own = names.iter().find(|name| &name.item_id == item);
            if !items.iter().any(|named| &named.id == item) {
                items.push(NamedItem {
                    id: item.clone(),
                    name: own.map_or(item, |own| &own.name).clone(),
                });
            }
        }
        let asked = matched.asked.as_deref();
        assert_eq!(
            index.order(asked, &matched.ids).ids,
            order(asked, &items).ids,
            "{name}"
        );
    }
}

#[test]
fn an_index_gives_back_the_dataset_it_was_built_from() {
    let vectors = fs::read_to_string(contracts().join("query/dataset.jsonl")).unwrap();
    for line in vectors.lines() {
        let vector: Value = serde_json::from_str(line).unwrap();
        let table =
            |key: &str| -> Vec<TableRow> { serde_json::from_value(vector[key].clone()).unwrap() };
        let game = vector["game"].as_str().unwrap();
        let release = Some("r".to_owned());
        let joined = || {
            let (items, printings, names) = (table("items"), table("printings"), table("names"));
            search_dataset(game, release.clone(), &items, &printings, &names)
        };
        assert_eq!(
            SearchIndex::new(game, joined()).dataset(),
            joined(),
            "{}",
            vector["name"]
        );
    }
}
