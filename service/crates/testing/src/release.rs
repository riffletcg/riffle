//! A small data release, made up for tests and laid out as releases are published.
//!
//! The store holds `index.json`, which lists every version of every dataset and names the
//! newest of each as its latest, and for each dataset and version a folder with its
//! `manifest.json` and one Parquet file per table at
//! `tables/<table>/game_id=mtg/part-0.parquet` (or `tables/<table>/part-0.parquet` for a
//! table of no one game). Each file is written with the table's published Arrow schema, read
//! from `contracts/tables/`, so a column the contracts change is a test that fails. The
//! manifest gives each file's size, digest, and row count, as the publish step writes them,
//! and `SHA256SUMS` each file's digest. The index, each manifest, and each `SHA256SUMS` are
//! signed by the platform's stand-in signer, which [`bucket`] checks with.
//!
//! The private players dataset, from [`players`], is a bucket of its own, laid out as the
//! private channel is: `players/<version>/` holds `players.parquet` and
//! `player_sources.parquet` beside the manifest.
//!
//! Every version holds one game, three sets, and a dozen cards; each version after the first
//! adds one card and one more day of prices. The market's versions also hold each priced
//! item's prices as `items/<item_id>.json`, as the publish step writes them for the edge,
//! which the service does not read.
//!
//! A release at Magic's scale, from [`at_scale`], adds thirty thousand made-up cards in three
//! hundred sets, about a hundred thousand printings, each with rules text, a type line,
//! colours, legality in twenty formats, and a price, so that what a search costs can be
//! measured at the size it will run at.

use std::collections::BTreeMap;
use std::path::Path as FilePath;
use std::sync::Arc;

use arrow_json::ReaderBuilder;
use arrow_json::reader::infer_json_schema_from_iterator;
use arrow_schema::{ArrowError, DataType, Field, Fields, Schema, TimeUnit};
use object_store::memory::InMemory;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use parquet::arrow::ArrowWriter;
use riffle_service_kernel::secret;
use riffle_service_releases::signing::{BUNDLE, SIGNER, StandIn};
use riffle_service_releases::{Bucket, LATEST, PRIVATE};
use serde_json::{Map, Value, json};

/// The one game the release covers.
pub const GAME: &str = "mtg";

/// The card every version but the first adds.
pub const ADDED: &str = "goblin-guide";

/// The vendor whose links pay Riffle a commission.
pub const AFFILIATE: &str = "cardshop";
/// The vendor whose links do not.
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
    ("metagame", &["events", "lists", "entries", "archetypes"]),
];

/// The tables whose rows belong to no one game.
const GAMELESS: &[&str] = &["currencies", "vendors", "rates"];

/// The made-up cards a release at Magic's scale adds, and the sets they are printed in.
pub const SCALE_ITEMS: usize = 30_000;
const SCALE_SETS: usize = 300;

/// The name of the `n`th version, counting from 0, in the form releases are versioned.
pub fn version(n: usize) -> String {
    format!("1.202612{:02}.0", n + 1)
}

/// The day the `n`th version was made, and the newest day it has prices for.
pub fn day(n: usize) -> String {
    format!("2026-12-{:02}", n + 1)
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
    made_up(count, 0).await
}

/// A store with one version of every dataset whose catalog is at Magic's scale: the dozen
/// cards and [`SCALE_ITEMS`] made-up ones.
pub async fn at_scale() -> Arc<InMemory> {
    made_up(1, SCALE_ITEMS).await
}

/// A store as a bucket whose signatures are checked as the stand-in signer made them. Every
/// store of the fixture has the same address, so the newest index loaded from one is the
/// newest of them all.
pub fn bucket(store: &Arc<InMemory>) -> Bucket {
    Bucket {
        address: "memory:///".to_owned(),
        store: store.clone(),
        verifier: Arc::new(StandIn::default()),
    }
}

/// A store with `count` versions of every dataset, each with `scale` made-up cards beside
/// the dozen.
async fn made_up(count: usize, scale: usize) -> Arc<InMemory> {
    let store = Arc::new(InMemory::new());
    let versions: Vec<String> = (0..count).map(version).collect();
    let mut index = Index::default();
    for (dataset, tables) in DATASETS {
        for (n, version) in versions.iter().enumerate() {
            let digest = publish(&*store, dataset, tables, version, n, scale).await;
            index.list(dataset, LATEST, version, n, digest);
        }
    }
    index.put(&*store).await;
    store
}

/// A bucket's index, as the publish step writes it: each version of each dataset, the
/// newest on each channel, and when it stops being trusted.
#[derive(Default)]
struct Index {
    current: Map<String, Value>,
    datasets: Map<String, Value>,
}

impl Index {
    /// List a version, the newest of its dataset on its channel so far.
    fn list(&mut self, dataset: &str, channel: &str, version: &str, n: usize, digest: String) {
        let listed = self
            .datasets
            .entry(dataset)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("a dataset's versions are a list");
        listed.push(json!({
            "version": version,
            "channel": channel,
            "created": format!("{}T06:00:00Z", day(n)),
            "bytes": 0,
            "manifest_url": manifest_of(dataset, version),
            "manifest_sha256": digest,
        }));
        self.current
            .insert(dataset.to_owned(), json!({ channel: version }));
    }

    /// Sign the index and put it at the bucket's root. It expires a week on, as the publish
    /// step's does.
    async fn put(self, store: &dyn ObjectStore) {
        let expires = time::OffsetDateTime::now_utc() + time::Duration::days(7);
        let index = json!({
            "index_version": "1.0.0",
            "updated": "2026-12-01T06:00:00Z",
            "serial": 1,
            "expires": expires.format(&time::format_description::well_known::Rfc3339).expect("a time can be written"),
            "current": self.current,
            "datasets": self.datasets,
        });
        put_signed(store, "index.json", to_json(&index)).await;
    }
}

async fn put(store: &dyn ObjectStore, path: &str, bytes: Vec<u8>) {
    store
        .put(&Path::from(path), bytes.into())
        .await
        .expect("a store in memory takes any file");
}

async fn read(store: &dyn ObjectStore, path: &str) -> Value {
    let bytes = store
        .get(&Path::from(path))
        .await
        .expect("the file is in the store")
        .bytes()
        .await
        .expect("the file can be read");
    serde_json::from_slice(&bytes).expect("the file is JSON")
}

fn to_json(value: &Value) -> Vec<u8> {
    serde_json::to_vec_pretty(value).expect("a value is JSON")
}

/// Put a version's manifest and its `SHA256SUMS`, which names every file the manifest does,
/// each signed; the manifest's digest, for the index.
async fn put_manifest(
    store: &dyn ObjectStore,
    dataset: &str,
    version: &str,
    manifest: &Value,
) -> String {
    let listed = |key: &str| manifest[key].as_array().cloned().unwrap_or_default();
    let sums: String = listed("tables")
        .iter()
        .chain(&listed("other_files"))
        .map(|file| {
            format!(
                "{}  {}\n",
                file["sha256"].as_str().unwrap(),
                file["path"].as_str().unwrap()
            )
        })
        .collect();
    put_signed(
        store,
        &format!("{dataset}/{version}/SHA256SUMS"),
        sums.into_bytes(),
    )
    .await;
    let bytes = to_json(manifest);
    let digest = secret::digest_of(&bytes);
    put_signed(store, &manifest_of(dataset, version), bytes).await;
    digest
}

/// The private players dataset at one version, in a bucket of its own: each player as
/// `(player_id, source, handle, show_handle)`, and each source as `(source, show_handle,
/// profile_url, title, games)`.
pub async fn players(
    version: &str,
    players: &[(&str, &str, &str, bool)],
    sources: &[(&str, bool, &str, &str, &[&str])],
) -> Arc<InMemory> {
    let store = Arc::new(InMemory::new());
    let utf8 = |name: &str| Field::new(name, DataType::Utf8, false);
    let shown = Field::new("show_handle", DataType::Boolean, false);
    let tables = [
        (
            "players",
            Schema::new(vec![utf8("player_id"), utf8("source"), utf8("handle"), shown.clone()]),
            players
                .iter()
                .map(|(player_id, source, handle, show)| {
                    json!({ "player_id": player_id, "source": source, "handle": handle, "show_handle": show })
                })
                .collect::<Vec<_>>(),
        ),
        (
            "player_sources",
            Schema::new(vec![
                utf8("source"),
                shown,
                utf8("profile_url"),
                utf8("title"),
                Field::new_list("games", Field::new_list_field(DataType::Utf8, false), false),
            ]),
            sources
                .iter()
                .map(|(source, show, profile_url, title, games)| {
                    json!({ "source": source, "show_handle": show, "profile_url": profile_url,
                            "title": title, "games": games })
                })
                .collect(),
        ),
    ];
    let mut files = Vec::new();
    for (table, schema, rows) in tables {
        let bytes = parquet(Arc::new(schema), table, &rows);
        let path = format!("{table}.parquet");
        files.push(json!({
            "table": table,
            "path": path,
            "bytes": bytes.len(),
            "sha256": secret::digest_of(&bytes),
            "rows": rows.len(),
        }));
        put(&*store, &format!("players/{version}/{path}"), bytes).await;
    }
    let manifest = manifest("players", version, PRIVATE, 0, files, Vec::new());
    let digest = put_manifest(&*store, "players", version, &manifest).await;
    let mut index = Index::default();
    index.list("players", PRIVATE, version, 0, digest);
    index.put(&*store).await;
    store
}

/// A version's manifest, with the fields the service reads and the fixture's licence.
fn manifest(
    dataset: &str,
    version: &str,
    channel: &str,
    n: usize,
    tables: Vec<Value>,
    others: Vec<Value>,
) -> Value {
    json!({
        "manifest_version": "2.0.0",
        "dataset": dataset,
        "version": version,
        "channel": channel,
        "created": format!("{}T06:00:00Z", day(n)),
        "license": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/" },
        "attributions": { "fixture": "Made up for the service's tests." },
        "permissions": { "fixture": ["release", "show"] },
        "tables": tables,
        "other_files": others,
    })
}

/// Publish one version of a dataset, and give its manifest's digest.
async fn publish(
    store: &dyn ObjectStore,
    dataset: &str,
    tables: &[&str],
    version: &str,
    n: usize,
    scale: usize,
) -> String {
    let mut files = Vec::new();
    for table in tables {
        let mut rows = rows(table, n);
        rows.extend(at_scale_rows(table, scale));
        let bytes = parquet(Arc::new(published(dataset, table)), table, &rows);
        files.push(listed(&bytes, rows.len(), table));
        put(
            store,
            &format!("{dataset}/{version}/{}", table_file(table)),
            bytes,
        )
        .await;
    }
    let mut others = Vec::new();
    if dataset == "market" {
        for (path, bytes) in priced_items(n) {
            others.push(json!({
                "path": path,
                "bytes": bytes.len(),
                "sha256": secret::digest_of(&bytes),
            }));
            put(store, &format!("{dataset}/{version}/{path}"), bytes).await;
        }
    }
    let manifest = manifest(dataset, version, LATEST, n, files, others);
    put_manifest(store, dataset, version, &manifest).await
}

/// What a manifest says of a table's file.
fn listed(bytes: &[u8], rows: usize, table: &str) -> Value {
    json!({
        "table": table,
        "path": table_file(table),
        "bytes": bytes.len(),
        "sha256": secret::digest_of(bytes),
        "rows": rows,
    })
}

/// Each priced item's prices on the `n`th version's newest day, as a file of its own for
/// the edge, by its path in the release.
fn priced_items(n: usize) -> Vec<(String, Vec<u8>)> {
    PRICED
        .iter()
        .map(|(set, item)| {
            let product = product(set, item);
            let prices: Vec<Value> = [AFFILIATE, PLAIN]
                .map(|vendor| json!({ "vendor": vendor, "product_id": product, "price": price(vendor, &product, n) }))
                .into();
            let file = json!({ "item_id": item, "date": day(n), "prices": prices });
            (
                format!("items/{item}.json"),
                serde_json::to_vec(&file).expect("an item's prices are JSON"),
            )
        })
        .collect()
}

/// Rewrite one table of the `n`th version with a column its contract does not have, every
/// row holding the value given, of the type Arrow reads it as, and the manifest, the
/// checksums, and the index to match, each signed again, as a release a broken build made
/// would hold: every check of the file passes, and only what the column holds is wrong.
pub async fn add_column(
    store: &dyn ObjectStore,
    dataset: &str,
    n: usize,
    table: &str,
    name: &str,
    value: Value,
) {
    let column = json!({ name: value.clone() });
    let inferred = infer_json_schema_from_iterator(std::iter::once(Ok::<_, ArrowError>(column)))
        .expect("Arrow reads a type from any JSON value");
    let fields: Vec<Field> = published(dataset, table)
        .fields()
        .iter()
        .chain(inferred.fields())
        .map(|field| field.as_ref().clone())
        .collect();
    let rows: Vec<Value> = rows(table, n)
        .into_iter()
        .map(|mut row| {
            row[name] = value.clone();
            row
        })
        .collect();
    let bytes = parquet(Arc::new(Schema::new(fields)), table, &rows);
    let version = version(n);
    put(
        store,
        &format!("{dataset}/{version}/{}", table_file(table)),
        bytes.clone(),
    )
    .await;
    change_manifest(store, dataset, &version, |manifest| {
        let entries = manifest["tables"]
            .as_array_mut()
            .expect("a manifest lists its tables");
        for entry in entries.iter_mut() {
            if entry["table"] == table {
                *entry = listed(&bytes, rows.len(), table);
            }
        }
    })
    .await;
}

/// Change a version's manifest, and write its checksums, its signatures, and the index's
/// digest of it again, as a publish step would that wrote it so.
pub async fn change_manifest(
    store: &dyn ObjectStore,
    dataset: &str,
    version: &str,
    edit: impl FnOnce(&mut Value),
) {
    let mut manifest = read(store, &manifest_of(dataset, version)).await;
    edit(&mut manifest);
    let digest = put_manifest(store, dataset, version, &manifest).await;
    change_index(store, |index| {
        for listed in index["datasets"][dataset]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if listed["version"] == version {
                listed["manifest_sha256"] = json!(digest);
            }
        }
    })
    .await;
}

/// Change the bucket's index, and sign it again.
pub async fn change_index(store: &dyn ObjectStore, edit: impl FnOnce(&mut Value)) {
    let mut index = read(store, "index.json").await;
    edit(&mut index);
    put_signed(store, "index.json", to_json(&index)).await;
}

/// Put a file of a release, signed by the stand-in signer as the release workflow signs.
pub async fn put_signed(store: &dyn ObjectStore, path: &str, bytes: Vec<u8>) {
    let bundle = StandIn::default().sign(&bytes, &SIGNER, "2026-12-01T06:00:00Z");
    put(store, &format!("{path}{BUNDLE}"), bundle).await;
    put(store, path, bytes).await;
}

/// A card: its id, name, type line, colours, mana cost, rarity, and the sets it was
/// printed in.
struct Card {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    colors: &'static [&'static str],
    mana_cost: &'static str,
    rarity: &'static str,
    sets: &'static [&'static str],
}

const fn card(
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    colors: &'static [&'static str],
    mana_cost: &'static str,
    rarity: &'static str,
    sets: &'static [&'static str],
) -> Card {
    Card {
        id,
        name,
        kind,
        colors,
        mana_cost,
        rarity,
        sets,
    }
}

impl Card {
    /// The card's mana value: each number in its cost counts as much, and each other symbol
    /// as one.
    fn mana_value(&self) -> i64 {
        self.mana_cost
            .split(['{', '}'])
            .filter(|symbol| !symbol.is_empty())
            .map(|symbol| symbol.parse().unwrap_or(1))
            .sum()
    }
}

const CARDS: &[Card] = &[
    card(
        "ancestral-recall",
        "Ancestral Recall",
        "Instant",
        &["u"],
        "{U}",
        "rare",
        &["lea"],
    ),
    card(
        "birds-of-paradise",
        "Birds of Paradise",
        "Creature — Bird",
        &["g"],
        "{G}",
        "rare",
        &["lea", "m10"],
    ),
    card(
        "black-lotus",
        "Black Lotus",
        "Artifact",
        &[],
        "{0}",
        "rare",
        &["lea"],
    ),
    card(
        "counterspell",
        "Counterspell",
        "Instant",
        &["u"],
        "{U}{U}",
        "uncommon",
        &["lea", "2xm"],
    ),
    card(
        "dark-ritual",
        "Dark Ritual",
        "Instant",
        &["b"],
        "{B}",
        "common",
        &["lea"],
    ),
    card(
        "giant-growth",
        "Giant Growth",
        "Instant",
        &["g"],
        "{G}",
        "common",
        &["lea", "m10"],
    ),
    card(
        "lightning-bolt",
        "Lightning Bolt",
        "Instant",
        &["r"],
        "{R}",
        "common",
        &["lea", "m10", "2xm"],
    ),
    card(
        "llanowar-elves",
        "Llanowar Elves",
        "Creature — Elf Druid",
        &["g"],
        "{G}",
        "common",
        &["lea", "m10"],
    ),
    card(
        "serra-angel",
        "Serra Angel",
        "Creature — Angel",
        &["w"],
        "{3}{W}{W}",
        "uncommon",
        &["lea", "m10"],
    ),
    card(
        "shivan-dragon",
        "Shivan Dragon",
        "Creature — Dragon",
        &["r"],
        "{4}{R}{R}",
        "rare",
        &["lea", "m10"],
    ),
    card(
        "sol-ring",
        "Sol Ring",
        "Artifact",
        &[],
        "{1}",
        "uncommon",
        &["lea", "2xm"],
    ),
    card(
        "wrath-of-god",
        "Wrath of God",
        "Sorcery",
        &["w"],
        "{2}{W}{W}",
        "rare",
        &["lea", "2xm"],
    ),
];

const GOBLIN_GUIDE: Card = card(
    ADDED,
    "Goblin Guide",
    "Creature — Goblin Scout",
    &["r"],
    "{R}",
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

/// The sets, as id, code, name, kind, and the day each came out. Mirage has no printings, so
/// its card count is empty.
const SETS: &[(&str, &str, &str, &str, &str)] = &[
    ("lea", "LEA", "Limited Edition Alpha", "core", "1993-08-05"),
    ("mir", "MIR", "Mirage", "expansion", "1996-10-08"),
    ("m10", "M10", "Magic 2010", "core", "2009-07-17"),
    ("2xm", "2XM", "Double Masters", "masters", "2020-08-07"),
];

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
        "sets" => SETS
            .iter()
            .map(|(set, code, name, kind, day)| {
                let count = printed.iter().filter(|(_, printed, _)| printed == set).count();
                json!({ "set_id": set, "code": code, "name": name, "set_type": kind, "released_at": day,
                        "card_count": (count > 0).then_some(count) })
            })
            .collect(),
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
                    "name": card.name, "type": card.kind, "mana_cost": card.mana_cost,
                    "colors": card.colors, "mana_value": card.mana_value(), "cost": card.mana_value(),
                    "legalities": { "vintage": "legal" },
                })
            })
            .collect(),
        "search_printings" => printed
            .iter()
            .map(|(card, set, number)| {
                let product = product(set, card.id);
                // The lowest price on the newest day: Big Box's, which adds no markup.
                let prices = if PRICED.contains(&(*set, card.id)) {
                    json!({ "usd": price(PLAIN, &product, n) })
                } else {
                    json!({})
                };
                json!({
                    "product_id": product, "item_id": card.id, "set": set,
                    "number": format!("{number:03}"), "lang": "en", "rarity": card.rarity,
                    "finishes": finishes(set), "prices": prices,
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
        // The second list has no archetype the method could name.
        "archetypes" => vec![
            json!({ "list_id": "list-1", "event_id": "event-1", "archetype": "Burn", "method": "fixture", "method_version": "1" }),
        ],
        _ => unreachable!("every table has rows"),
    }
}

/// The words a made-up card's name is put together from: one of each list, so that every
/// card of a release at scale has a name of its own.
const NAME_FIRST: &[&str] = &[
    "Ashen", "Brazen", "Cinder", "Dusk", "Ember", "Feral", "Gilded", "Hollow", "Iron", "Jade",
    "Keen", "Lunar", "Mire", "Night", "Obsidian", "Pale", "Quiet", "Rune", "Storm", "Thorn",
    "Umber", "Vast", "Wild", "Young", "Zealous", "Amber", "Bleak", "Crimson", "Deep", "Elder",
    "Frost", "Grave", "High", "Ivory", "Jagged", "Kindled", "Lost", "Mossy", "Noble", "Old",
];
const NAME_SECOND: &[&str] = &[
    "Wanderer", "Sentinel", "Drake", "Oracle", "Pact", "Herald", "Warden", "Bloom", "Rider",
    "Shade", "Golem", "Sigil", "Hunter", "Tide", "Mystic", "Titan", "Lantern", "Spire", "Wyrm",
    "Chant", "Reaver", "Seer", "Beacon", "Hound", "Relic", "Squire", "Vow", "Monk", "Charm",
    "Blade", "Crown", "Wisp", "Engine", "Rite", "Stag", "Mantle", "Envoy", "Brute", "Echo", "Gate",
];
const NAME_THIRD: &[&str] = &[
    "of the Vale",
    "of Ruin",
    "of the Deep",
    "of Dawn",
    "of Embers",
    "of the Wilds",
    "of Ash",
    "of the Tides",
    "of Thorns",
    "of Night",
    "of the Spire",
    "of Storms",
    "of Bones",
    "of the Grove",
    "of Iron",
    "of Mists",
    "of the Sun",
    "of Frost",
    "of Echoes",
    "of Kings",
];

/// The type lines of made-up cards, two in five a creature's, as in Magic.
const SCALE_TYPES: &[&str] = &[
    "Creature — Elf Druid",
    "Instant",
    "Creature — Human Soldier",
    "Sorcery",
    "Artifact",
    "Creature — Dragon",
    "Enchantment — Aura",
    "Land",
    "Creature — Zombie Wizard",
    "Legendary Creature — Angel",
];

/// The sentences of made-up rules text.
const SCALE_RULES: &[&str] = &[
    "Flying.",
    "When this enters, draw a card.",
    "Target creature gets +2/+2 until end of turn.",
    "Destroy target artifact or enchantment.",
    "Whenever another creature you control dies, you gain 1 life.",
    "Add one mana of any color.",
    "Counter target spell unless its controller pays {2}.",
    "Choose one — Return target creature card from your graveyard to your hand; or create a 1/1 white Spirit creature token with flying.",
    "Sacrifice this: It deals 2 damage to any target.",
    "At the beginning of your upkeep, scry 1.",
    "Each opponent discards a card.",
    "Trample, haste.",
];

/// The colours of made-up cards, each set of them as the release writes it.
const SCALE_COLORS: &[&[&str]] = &[
    &["W"],
    &["U"],
    &["B"],
    &["R"],
    &["G"],
    &[],
    &["W", "U"],
    &["B", "R"],
    &["R", "G"],
    &["G", "W"],
];

/// The formats a made-up card's legality is given in.
const SCALE_FORMATS: &[&str] = &[
    "standard",
    "pioneer",
    "modern",
    "legacy",
    "vintage",
    "commander",
    "pauper",
    "historic",
    "timeless",
    "alchemy",
    "explorer",
    "brawl",
    "oathbreaker",
    "penny",
    "duel",
    "oldschool",
    "premodern",
    "predh",
    "gladiator",
    "future",
];

/// A printing at scale: its product id, its set, and its number there.
type Printed = (String, String, usize);

/// A made-up card of a release at scale, from its number.
struct Made {
    id: String,
    name: String,
    kind: &'static str,
    text: String,
    colors: &'static [&'static str],
    mana_value: usize,
    rarity: &'static str,
}

impl Made {
    fn new(k: usize) -> Self {
        let rules = (0..1 + k % 3)
            .map(|line| SCALE_RULES[(k * 5 + line * 7) % SCALE_RULES.len()])
            .collect::<Vec<_>>()
            .join("\n");
        Self {
            id: format!("made-{k:05}"),
            name: format!(
                "{} {} {}",
                NAME_FIRST[k % NAME_FIRST.len()],
                NAME_SECOND[(k / NAME_FIRST.len()) % NAME_SECOND.len()],
                NAME_THIRD[(k / (NAME_FIRST.len() * NAME_SECOND.len())) % NAME_THIRD.len()],
            ),
            kind: SCALE_TYPES[k % SCALE_TYPES.len()],
            text: rules,
            colors: SCALE_COLORS[k % SCALE_COLORS.len()],
            mana_value: k % 8,
            rarity: ["common", "uncommon", "rare", "mythic"][k % 4],
        }
    }

    /// Each card with its printings. Each card has one to six, about three and a half on
    /// average, numbered in each set in the order made.
    fn printings(scale: usize) -> Vec<(Made, Vec<Printed>)> {
        let mut numbers = vec![0; SCALE_SETS];
        (0..scale)
            .map(|k| {
                let made = Self::new(k);
                let printed = (0..1 + k % 6)
                    .map(|j| {
                        let set = (k * 7 + j * 31) % SCALE_SETS;
                        numbers[set] += 1;
                        let set_id = format!("s{set:03}");
                        (product(&set_id, &made.id), set_id, numbers[set])
                    })
                    .collect();
                (made, printed)
            })
            .collect()
    }
}

/// The rows a release at scale adds to a table: none to a table whose rows are not about
/// cards, and none at all for a scale of none.
fn at_scale_rows(table: &str, scale: usize) -> Vec<Value> {
    if scale == 0 {
        return Vec::new();
    }
    let printed = Made::printings(scale);
    let printings = || {
        printed
            .iter()
            .flat_map(|(made, printings)| printings.iter().map(move |printing| (made, printing)))
    };
    match table {
        "sets" => (0..SCALE_SETS)
            .map(|set| {
                json!({ "set_id": format!("s{set:03}"), "code": format!("S{set:03}"), "name": format!("Made-up Set {set}"),
                        "set_type": "expansion", "released_at": format!("{}-06-01", 1994 + set / 12) })
            })
            .collect(),
        "items" => printed
            .iter()
            .map(|(made, _)| json!({ "item_id": made.id, "component": "card", "name": made.name, "collectible": true }))
            .collect(),
        "products" => printings()
            .map(|(made, (product_id, set_id, _))| {
                json!({ "product_id": product_id, "product_type": "printing", "set_id": set_id,
                        "name": made.name, "markets": ["paper"] })
            })
            .collect(),
        "printings" => printings()
            .map(|(made, (product_id, _, number))| {
                json!({ "product_id": product_id, "item_id": made.id, "collector_number": format!("{number:03}"),
                        "lang": "en", "rarity": made.rarity, "finishes": ["nonfoil", "foil"] })
            })
            .collect(),
        "legalities" => printed
            .iter()
            .flat_map(|(made, _)| {
                ["vintage", "modern"].map(|format| {
                    json!({ "format": format, "item_id": made.id, "market": "paper", "status": "legal" })
                })
            })
            .collect(),
        "search_items" => printed
            .iter()
            .map(|(made, _)| {
                let legalities: Map<String, Value> = SCALE_FORMATS
                    .iter()
                    .enumerate()
                    .map(|(at, format)| {
                        let status = if (made.mana_value + at) % 5 == 0 { "not_legal" } else { "legal" };
                        ((*format).to_owned(), json!(status))
                    })
                    .collect();
                json!({
                    "item_id": made.id, "component": "card", "collectible": true, "name": made.name,
                    "type": made.kind, "text": made.text, "colors": made.colors, "color_identity": made.colors,
                    "mana_value": made.mana_value, "cost": made.mana_value,
                    "power": made.kind.contains("Creature").then_some(made.mana_value),
                    "toughness": made.kind.contains("Creature").then_some(made.mana_value + 1),
                    "legalities": legalities, "tags": ["made-up"],
                })
            })
            .collect(),
        "search_printings" => printings()
            .map(|(made, (product_id, set_id, number))| {
                json!({
                    "product_id": product_id, "item_id": made.id, "set": set_id,
                    "number": format!("{number:03}"), "lang": "en", "rarity": made.rarity,
                    "finishes": ["nonfoil", "foil"],
                    "prices": { "usd": format!("{}.{:02}", number % 40, number % 100) },
                })
            })
            .collect(),
        "search_names" => printed
            .iter()
            .map(|(made, _)| {
                json!({ "item_id": made.id, "lang": "en", "name": made.name,
                        "folded": riffle_core_names::fold(&made.name), "from": "printed" })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// One table's rows as a Parquet file, in a schema, usually the table's published one. A
/// column the rows leave out is null, or, where the schema does not allow null, the plainest
/// value of its type; the game's id is filled in for a table of one game.
fn parquet(schema: Arc<Schema>, table: &str, rows: &[Value]) -> Vec<u8> {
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
        .unwrap_or_else(|error| panic!("{table}'s rows fit its schema: {error}"));
    let mut writer =
        ArrowWriter::try_new(Vec::new(), schema, None).expect("a Parquet file can be begun");
    // A table with no rows decodes to no batch, and its file holds the schema alone.
    if let Some(batch) = decoder.flush().expect("the rows decode") {
        writer.write(&batch).expect("the rows are written");
    }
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
        "decimal" => DataType::Decimal128(
            u8::try_from(number("precision")).expect("a decimal's precision fits a byte"),
            i8::try_from(number("scale")).expect("a decimal's scale fits a byte"),
        ),
        "list" => DataType::List(Arc::new(children[0].clone())),
        "fixedsizelist" => {
            let size = i32::try_from(number("listSize")).expect("a list's size fits an i32");
            DataType::FixedSizeList(Arc::new(children[0].clone()), size)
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
                let schema = Arc::new(published(dataset, table));
                let mut rows = rows(table, 1);
                rows.extend(at_scale_rows(table, 10));
                assert!(
                    !parquet(schema, table, &rows).is_empty(),
                    "{dataset}.{table}"
                );
            }
        }
    }
}
