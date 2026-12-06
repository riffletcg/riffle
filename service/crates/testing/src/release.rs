//! A small data release, made up for tests and laid out as releases are published.
//!
//! The store holds `index.json`, which lists every version of every dataset and names the
//! newest of each as its latest, and for each dataset and version a folder with its
//! `manifest.json` and one Parquet file per table at
//! `tables/<table>/game_id=mtg/part-0.parquet` (or `tables/<table>/part-0.parquet` for a
//! table of no one game). Each file is written with the table's published Arrow schema, read
//! from `contracts/tables/`, so a column the contracts change is a test that fails. The
//! manifest gives each file's size, digest, and row count, as the publish step writes them.
//!
//! Every version holds one game, three sets, and a dozen cards; each version after the first
//! adds one card and one more day of prices.

use std::collections::BTreeMap;
use std::path::Path as FilePath;
use std::sync::Arc;

use arrow_json::ReaderBuilder;
use arrow_schema::{DataType, Field, Fields, Schema, TimeUnit};
use object_store::memory::InMemory;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use parquet::arrow::ArrowWriter;
use riffle_service_kernel::secret;
use serde_json::{Map, Value, json};

/// The one game the release covers.
pub const GAME: &str = "mtg";

/// The card every version but the first adds.
pub const ADDED: &str = "goblin-guide";

/// The vendor whose links pay Riffle a commission, and the one whose do not.
pub const AFFILIATE: &str = "cardshop";
pub const PLAIN: &str = "bigbox";

/// The datasets the release holds, and their tables.
const DATASETS: &[(&str, &[&str])] = &[
    (
        "catalog",
        &[
            "games",
            "sets",
            "items",
            "products",
            "printings",
            "rulings",
            "legalities",
        ],
    ),
    (
        "search",
        &["search_items", "search_printings", "search_names"],
    ),
    ("market", &["currencies", "vendors", "prices", "rates"]),
    ("metagame", &["events", "lists", "entries"]),
];

/// The tables whose rows belong to no one game.
const GAMELESS: &[&str] = &["currencies", "vendors", "rates"];

/// The name of the `n`th version, counting from 0, in the form releases are versioned.
pub fn version(n: usize) -> String {
    format!("1.202612{:02}.0", n + 1)
}

/// The day the `n`th version was made, and the newest day it has prices for.
pub fn day(n: usize) -> String {
    format!("2026-12-{:02}", n + 1)
}

/// Where a version's manifest is, for the catalog dataset.
pub fn manifest_path(version: &str) -> String {
    manifest_of("catalog", version)
}

fn manifest_of(dataset: &str, version: &str) -> String {
    format!("{dataset}/{version}/manifest.json")
}

/// Where one of a version's catalog tables is.
pub fn table_path(version: &str, table: &str) -> String {
    format!("catalog/{version}/{}", table_file(table))
}

fn table_file(table: &str) -> String {
    if GAMELESS.contains(&table) {
        format!("tables/{table}/part-0.parquet")
    } else {
        format!("tables/{table}/game_id={GAME}/part-0.parquet")
    }
}

/// A store with `count` versions of every dataset, the newest of each named the latest.
pub async fn releases(count: usize) -> Arc<InMemory> {
    let store = Arc::new(InMemory::new());
    let versions: Vec<String> = (0..count).map(version).collect();
    let mut current = Map::new();
    let mut datasets = Map::new();
    for (dataset, tables) in DATASETS {
        for (n, version) in versions.iter().enumerate() {
            publish(&*store, dataset, tables, version, n).await;
        }
        let listed: Vec<Value> = versions
            .iter()
            .enumerate()
            .map(|(n, version)| {
                json!({
                    "version": version,
                    "channel": "latest",
                    "created": format!("{}T06:00:00Z", day(n)),
                    "bytes": 0,
                    "manifest_url": manifest_of(dataset, version),
                    "manifest_sha256": "0".repeat(64),
                })
            })
            .collect();
        let latest = versions.last().cloned().unwrap_or_default();
        current.insert((*dataset).to_owned(), json!({ "latest": latest }));
        datasets.insert((*dataset).to_owned(), Value::Array(listed));
    }
    let index = json!({
        "index_version": "1.0.0",
        "updated": "2026-12-01T06:00:00Z",
        "serial": 1,
        "expires": "2027-01-01T06:00:00Z",
        "current": current,
        "datasets": datasets,
    });
    put(
        &*store,
        "index.json",
        serde_json::to_vec_pretty(&index).expect("the index is JSON"),
    )
    .await;
    store
}

async fn put(store: &dyn ObjectStore, path: &str, bytes: Vec<u8>) {
    store
        .put(&Path::from(path), bytes.into())
        .await
        .expect("a store in memory takes any file");
}

async fn publish(store: &dyn ObjectStore, dataset: &str, tables: &[&str], version: &str, n: usize) {
    let mut files = Vec::new();
    for table in tables {
        let rows = rows(table, n);
        let bytes = parquet(dataset, table, &rows);
        files.push(json!({
            "table": table,
            "path": table_file(table),
            "bytes": bytes.len(),
            "sha256": secret::digest_of(&bytes),
            "rows": rows.len(),
        }));
        put(
            store,
            &format!("{dataset}/{version}/{}", table_file(table)),
            bytes,
        )
        .await;
    }
    let manifest = json!({
        "manifest_version": "2.0.0",
        "dataset": dataset,
        "version": version,
        "channel": "latest",
        "created": format!("{}T06:00:00Z", day(n)),
        "license": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/" },
        "attributions": { "fixture": "Made up for the service's tests." },
        "permissions": { "fixture": ["release", "show"] },
        "tables": files,
    });
    put(
        store,
        &manifest_of(dataset, version),
        serde_json::to_vec_pretty(&manifest).expect("the manifest is JSON"),
    )
    .await;
}

/// A card: its id, name, type line, colours, mana value, rarity, and the sets it was
/// printed in.
struct Card {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    colors: &'static [&'static str],
    mana_value: i64,
    rarity: &'static str,
    sets: &'static [&'static str],
}

const fn card(
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    colors: &'static [&'static str],
    mana_value: i64,
    rarity: &'static str,
    sets: &'static [&'static str],
) -> Card {
    Card {
        id,
        name,
        kind,
        colors,
        mana_value,
        rarity,
        sets,
    }
}

const CARDS: &[Card] = &[
    card(
        "ancestral-recall",
        "Ancestral Recall",
        "Instant",
        &["u"],
        1,
        "rare",
        &["lea"],
    ),
    card(
        "birds-of-paradise",
        "Birds of Paradise",
        "Creature — Bird",
        &["g"],
        1,
        "rare",
        &["lea", "m10"],
    ),
    card(
        "black-lotus",
        "Black Lotus",
        "Artifact",
        &[],
        0,
        "rare",
        &["lea"],
    ),
    card(
        "counterspell",
        "Counterspell",
        "Instant",
        &["u"],
        2,
        "uncommon",
        &["lea", "2xm"],
    ),
    card(
        "dark-ritual",
        "Dark Ritual",
        "Instant",
        &["b"],
        1,
        "common",
        &["lea"],
    ),
    card(
        "giant-growth",
        "Giant Growth",
        "Instant",
        &["g"],
        1,
        "common",
        &["lea", "m10"],
    ),
    card(
        "lightning-bolt",
        "Lightning Bolt",
        "Instant",
        &["r"],
        1,
        "common",
        &["lea", "m10", "2xm"],
    ),
    card(
        "llanowar-elves",
        "Llanowar Elves",
        "Creature — Elf Druid",
        &["g"],
        1,
        "common",
        &["lea", "m10"],
    ),
    card(
        "serra-angel",
        "Serra Angel",
        "Creature — Angel",
        &["w"],
        5,
        "uncommon",
        &["lea", "m10"],
    ),
    card(
        "shivan-dragon",
        "Shivan Dragon",
        "Creature — Dragon",
        &["r"],
        6,
        "rare",
        &["lea", "m10"],
    ),
    card(
        "sol-ring",
        "Sol Ring",
        "Artifact",
        &[],
        1,
        "uncommon",
        &["lea", "2xm"],
    ),
    card(
        "wrath-of-god",
        "Wrath of God",
        "Sorcery",
        &["w"],
        4,
        "rare",
        &["lea", "2xm"],
    ),
];

const GOBLIN_GUIDE: Card = card(
    ADDED,
    "Goblin Guide",
    "Creature — Goblin Scout",
    &["r"],
    1,
    "rare",
    &["2xm"],
);

/// The card that turned out to be another, kept so old references still resolve.
const MERGED: &str = "lightning-bolt-alpha";

fn cards(n: usize) -> Vec<&'static Card> {
    let added = (n > 0).then_some(&GOBLIN_GUIDE);
    CARDS.iter().chain(added).collect()
}

/// The id of a card's printing in a set.
pub fn product(set: &str, item: &str) -> String {
    format!("{set}-{item}")
}

/// What one copy of a printing sells for at a vendor on the `day`th day, in dollars: it
/// rises by a cent a day, so a history is easy to check.
pub fn price(vendor: &str, product: &str, day: usize) -> String {
    let base = if product.contains("black-lotus") {
        20000
    } else {
        100
    };
    let markup = if vendor == AFFILIATE { 10 } else { 0 };
    let cents = base + markup + day;
    format!("{}.{:02}0000", cents / 100, cents % 100)
}

/// The printings every price is given for.
pub const PRICED: &[(&str, &str)] = &[("lea", "black-lotus"), ("m10", "lightning-bolt")];

fn printings(cards: &[&'static Card]) -> Vec<(&'static Card, &'static str, usize)> {
    let mut printings = Vec::new();
    for card in cards {
        let number = CARDS
            .iter()
            .position(|known| known.id == card.id)
            .unwrap_or(CARDS.len())
            + 1;
        for set in card.sets {
            printings.push((*card, *set, number));
        }
    }
    printings
}

fn finishes(set: &str) -> Value {
    if set == "lea" {
        json!(["nonfoil"])
    } else {
        json!(["nonfoil", "foil"])
    }
}

fn rows(table: &str, n: usize) -> Vec<Value> {
    let cards = cards(n);
    let printed = printings(&cards);
    match table {
        "games" => vec![json!({
            "game_id": GAME,
            "name": "Magic: The Gathering",
            "components": ["card"],
            "markets": ["paper", "mtgo"],
            "finishes": ["nonfoil", "foil"],
        })],
        "sets" => vec![
            json!({ "set_id": "lea", "code": "LEA", "name": "Limited Edition Alpha", "set_type": "core", "released_at": "1993-08-05" }),
            json!({ "set_id": "m10", "code": "M10", "name": "Magic 2010", "set_type": "core", "released_at": "2009-07-17" }),
            json!({ "set_id": "2xm", "code": "2XM", "name": "Double Masters", "set_type": "masters", "released_at": "2020-08-07" }),
        ],
        "items" => {
            let mut items: Vec<Value> = cards
                .iter()
                .map(|card| json!({ "item_id": card.id, "component": "card", "name": card.name, "collectible": true }))
                .collect();
            items.push(json!({
                "item_id": MERGED, "component": "card", "name": "Lightning Bolt",
                "collectible": false, "merged_into": "lightning-bolt",
            }));
            items
        }
        "products" => printed
            .iter()
            .map(|(card, set, _)| {
                json!({
                    "product_id": product(set, card.id), "product_type": "printing",
                    "set_id": set, "name": card.name, "markets": ["paper"],
                })
            })
            .collect(),
        "printings" => printed
            .iter()
            .map(|(card, set, number)| {
                json!({
                    "product_id": product(set, card.id),
                    "item_id": card.id,
                    "collector_number": format!("{number:03}"),
                    "lang": "en",
                    "rarity": card.rarity,
                    "finishes": finishes(set),
                    "image_url": format!("https://images.riffle.test/{set}/{}.jpg", card.id),
                })
            })
            .collect(),
        "rulings" => [
            ("lightning-bolt", "2004-10-04", "It can target any target."),
            ("lightning-bolt", "2021-04-16", "It deals 3 damage."),
            ("wrath-of-god", "2004-10-04", "Creatures that regenerate are still destroyed."),
        ]
        .iter()
        .map(|(item, published, text)| {
            json!({
                "item_id": item, "published_at": published, "source": "wotc",
                "text_sha256": secret::digest(text), "text": text,
            })
        })
        .collect(),
        "legalities" => cards
            .iter()
            .flat_map(|card| {
                let vintage = if card.id == "black-lotus" || card.id == "ancestral-recall" { "restricted" } else { "legal" };
                let modern = if card.sets.iter().any(|set| *set != "lea") { "legal" } else { "not_legal" };
                [
                    json!({ "format": "vintage", "item_id": card.id, "market": "paper", "status": vintage }),
                    json!({ "format": "modern", "item_id": card.id, "market": "paper", "status": modern }),
                ]
            })
            .collect(),
        "search_items" => cards
            .iter()
            .map(|card| {
                json!({
                    "item_id": card.id, "component": "card", "collectible": true,
                    "name": card.name, "type": card.kind, "colors": card.colors,
                    "mana_value": card.mana_value, "cost": card.mana_value,
                    "legalities": { "vintage": "legal" },
                })
            })
            .collect(),
        "search_printings" => printed
            .iter()
            .map(|(card, set, number)| {
                json!({
                    "product_id": product(set, card.id), "item_id": card.id, "set": set,
                    "number": format!("{number:03}"), "lang": "en", "rarity": card.rarity,
                    "finishes": finishes(set),
                })
            })
            .collect(),
        "search_names" => cards
            .iter()
            .map(|card| {
                json!({
                    "item_id": card.id, "lang": "en", "name": card.name,
                    "folded": riffle_core_names::fold(card.name), "from": "printed",
                })
            })
            .collect(),
        "currencies" => vec![
            json!({ "currency": "USD", "name": "United States dollar", "kind": "money" }),
            json!({ "currency": "EUR", "name": "Euro", "kind": "money" }),
        ],
        "vendors" => vec![
            json!({ "vendor": AFFILIATE, "name": "Card Shop", "market": "paper", "currency": "USD",
                    "source": "fixture", "attribution": "Prices from Card Shop.", "affiliate": true }),
            json!({ "vendor": PLAIN, "name": "Big Box", "market": "paper", "currency": "USD",
                    "source": "fixture", "attribution": "Prices from Big Box.", "affiliate": false }),
        ],
        "prices" => (0..=n)
            .flat_map(|day_number| {
                PRICED.iter().flat_map(move |(set, item)| {
                    [AFFILIATE, PLAIN].map(|vendor| {
                        let product = product(set, item);
                        json!({
                            "date": day(day_number), "vendor": vendor, "source": "fixture",
                            "product_id": product, "finish": "nonfoil", "lang": "en",
                            "condition_scale": "any", "condition": "any", "currency": "USD",
                            "kind": "sell", "price": price(vendor, &product, day_number),
                        })
                    })
                })
            })
            .collect(),
        "rates" => (0..=n)
            .map(|day_number| {
                json!({ "date": day(day_number), "from_currency": "EUR", "to_currency": "USD",
                        "rate": "1.08000000", "source": "fixture" })
            })
            .collect(),
        "events" => vec![json!({
            "event_id": "event-1", "source": "fixture", "name": "Modern Challenge",
            "format": "modern", "kind": "challenge", "date": "2026-11-28", "players": 64,
            "url": "https://events.riffle.test/1",
        })],
        "lists" => vec![
            json!({ "list_id": "list-1", "event_id": "event-1", "kind": "deck", "player_id": "p-first", "rank": 1, "wins": 7, "losses": 1 }),
            json!({ "list_id": "list-2", "event_id": "event-1", "kind": "deck", "player_id": "p-second", "rank": 2, "wins": 6, "losses": 2 }),
        ],
        "entries" => vec![
            json!({ "list_id": "list-1", "section": "main", "line": 1, "name": "Lightning Bolt", "qty": 4, "item_id": "lightning-bolt" }),
            json!({ "list_id": "list-2", "section": "main", "line": 1, "name": "Counterspell", "qty": 4, "item_id": "counterspell" }),
        ],
        _ => unreachable!("every table has rows"),
    }
}

/// One table's rows as a Parquet file, in the table's published schema. A column the rows
/// leave out is null, or, where the schema does not allow null, the plainest value of its
/// type; the game's id is filled in for a table of one game.
fn parquet(dataset: &str, table: &str, rows: &[Value]) -> Vec<u8> {
    let schema = Arc::new(published(dataset, table));
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut row = row.as_object().expect("a row is a record").clone();
            for field in schema.fields() {
                if !row.contains_key(field.name()) {
                    let value = if field.name() == "game_id" && !GAMELESS.contains(&table) {
                        json!(GAME)
                    } else if field.is_nullable() {
                        Value::Null
                    } else {
                        plainest(field.data_type())
                    };
                    row.insert(field.name().clone(), value);
                }
            }
            Value::Object(row)
        })
        .collect();
    let mut decoder = ReaderBuilder::new(schema.clone())
        .build_decoder()
        .expect("a decoder takes any schema");
    decoder
        .serialize(&rows)
        .unwrap_or_else(|error| panic!("{dataset}.{table}'s rows fit its schema: {error}"));
    let batch = decoder
        .flush()
        .expect("the rows decode")
        .expect("there are rows");
    let mut writer =
        ArrowWriter::try_new(Vec::new(), schema, None).expect("a Parquet file can be begun");
    writer.write(&batch).expect("the rows are written");
    writer.into_inner().expect("the file is finished")
}

fn plainest(kind: &DataType) -> Value {
    match kind {
        DataType::Utf8 => json!(""),
        DataType::Boolean => json!(false),
        DataType::List(_) | DataType::FixedSizeList(_, _) => json!([]),
        DataType::Map(_, _) | DataType::Struct(_) => json!({}),
        DataType::Date32 => json!("2026-12-01"),
        DataType::Timestamp(_, _) => json!("2026-12-01T06:00:00Z"),
        DataType::Decimal128(_, _) => json!("0"),
        _ => json!(0),
    }
}

/// A table's published Arrow schema, read from its contract file.
pub fn published(dataset: &str, table: &str) -> Schema {
    let path = crate::service_root()
        .parent()
        .expect("the service is inside the repository")
        .join("contracts/tables")
        .join(format!("{dataset}.{table}.json"));
    let contract: Value = read_json(&path);
    let fields = contract["fields"]
        .as_array()
        .expect("a contract has fields");
    Schema::new(fields.iter().map(field).collect::<Vec<_>>())
}

fn read_json(path: &FilePath) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", path.display()));
    serde_json::from_str(&text).expect("a contract is JSON")
}

fn field(contract: &Value) -> Field {
    let name = contract["name"].as_str().expect("a field has a name");
    let nullable = contract["nullable"].as_bool().unwrap_or(true);
    let kind = &contract["type"];
    let children: Vec<Field> = contract["children"]
        .as_array()
        .map(|children| children.iter().map(field).collect())
        .unwrap_or_default();
    let number = |key: &str| kind[key].as_u64().expect("a type's size is a number");
    let data_type = match kind["name"].as_str().expect("a type has a name") {
        "utf8" => DataType::Utf8,
        "bool" => DataType::Boolean,
        "int" => match number("bitWidth") {
            16 => DataType::Int16,
            32 => DataType::Int32,
            _ => DataType::Int64,
        },
        "floatingpoint" if kind["precision"] == "SINGLE" => DataType::Float32,
        "floatingpoint" => DataType::Float64,
        "date" => DataType::Date32,
        // UTC as an offset, which the JSON decoder reads without a time zone database.
        "timestamp" => DataType::Timestamp(TimeUnit::Microsecond, Some("+00:00".into())),
        "decimal" => DataType::Decimal128(number("precision") as u8, number("scale") as i8),
        "list" => DataType::List(Arc::new(children[0].clone())),
        "fixedsizelist" => {
            DataType::FixedSizeList(Arc::new(children[0].clone()), number("listSize") as i32)
        }
        "map" => DataType::Map(Arc::new(children[0].clone()), false),
        "struct" => DataType::Struct(Fields::from(children)),
        other => panic!("the contracts use no type {other}"),
    };
    Field::new(name, data_type, nullable)
}

/// Every dataset and table the release holds, for a test that checks the service loads each.
pub fn tables() -> BTreeMap<&'static str, &'static [&'static str]> {
    DATASETS.iter().copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_the_fixture_is_written_in_its_published_schema() {
        for (dataset, tables) in DATASETS {
            for table in *tables {
                assert!(
                    !parquet(dataset, table, &rows(table, 1)).is_empty(),
                    "{dataset}.{table}"
                );
            }
        }
    }
}
