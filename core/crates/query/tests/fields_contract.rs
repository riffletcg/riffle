//! The fields each game's searches can name are published in the query contract, and the
//! published list is the one the parser uses.

use std::fs;
use std::path::Path;

use riffle_core_query::fields::{GAMES, Kind, all};
use serde_json::{Value, json};

fn kind(kind: &Kind) -> Value {
    match kind {
        Kind::Text => json!({"kind": "text"}),
        Kind::Keyword => json!({"kind": "keyword"}),
        Kind::Number => json!({"kind": "number"}),
        Kind::Ordered(ranks) => json!({"kind": "ordered", "values": ranks}),
        Kind::Colors { letters, within } => {
            let names: Vec<_> = letters
                .iter()
                .map(|(letter, name)| json!([letter, name]))
                .collect();
            json!({"kind": "colors", "values": names, "within": within})
        }
        Kind::Legality(statuses) => json!({"kind": "legality", "values": statuses}),
        Kind::Price(currency) => json!({"kind": "price", "currency": currency}),
        Kind::Date => json!({"kind": "date"}),
        Kind::Flag(word) => json!({"kind": "flag", "values": [word]}),
    }
}

#[test]
fn the_contract_publishes_every_field_of_every_game() {
    let mut games = serde_json::Map::new();
    for game in GAMES {
        let fields = all(game).unwrap().map(|field| {
            let mut published = json!({"names": field.names, "column": field.column});
            published
                .as_object_mut()
                .unwrap()
                .extend(kind(&field.kind).as_object().unwrap().clone());
            published
        });
        games.insert((*game).to_owned(), fields.collect());
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/query/fields.json");
    let published: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    if std::env::var_os("RIFFLE_BLESS").is_some() && published != Value::Object(games.clone()) {
        let text = serde_json::to_string_pretty(&games).unwrap();
        fs::write(&path, text + "\n").unwrap();
        return;
    }
    assert_eq!(published, Value::Object(games));
}
