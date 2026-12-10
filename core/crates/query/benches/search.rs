//! What a search costs over a hundred thousand made-up printings, about Magic's size, on
//! one thread: each query over rows as given, which folds their text as it reads, and asked
//! of a search index, which folded them once, as a host that keeps its rows does; and what
//! building the index costs.
//!
//! `cargo bench -p riffle-core-query` runs it. Criterion reports each case's rate as
//! elements a second, and an element is a row.

use std::collections::HashMap;
use std::hint::black_box;
use std::time::Duration;

use criterion::{
    BatchSize, BenchmarkId, Criterion, SamplingMode, Throughput, criterion_group, criterion_main,
};
use riffle_core_api::{Row, SearchDataset, Stamp, Value};
use riffle_core_query::{SearchIndex, parse};

const ROWS: usize = 100_000;

/// The searches measured: the two the service's load test found slow, and a number, a name,
/// and a negation for comparison.
const QUERIES: [&str; 5] = ["t:creature c:g", "o:draw", "mv>=3", "bolt", "-o:flying"];

const TYPES: [&str; 8] = [
    "Creature — Elf Druid",
    "Instant",
    "Creature — Human Soldier",
    "Sorcery",
    "Artifact",
    "Enchantment — Aura",
    "Land",
    "Legendary Creature — Angel",
];

const RULES: [&str; 10] = [
    "Flying.",
    "When this creature enters, draw a card.",
    "Target creature gets +2/+2 until end of turn.",
    "Destroy target artifact or enchantment.",
    "Whenever another creature you control dies, you gain 1 life.",
    "Counter target spell unless its controller pays {2}.",
    "Choose one —\n• Return target creature card from your graveyard to your hand.\n• Create a 1/1 white Spirit creature token with flying.",
    "Landfall — Whenever a land you control enters, put a +1/+1 counter on this creature.",
    "Sacrifice this artifact: It deals 2 damage to any target.",
    "At the beginning of your upkeep, scry 1.",
];

const WORDS: [&str; 12] = [
    "Ashen",
    "Brazen",
    "Lightning",
    "Dusk",
    "Ember",
    "Bolt",
    "Gilded",
    "Hollow",
    "Lim-Dûl’s",
    "Storm",
    "Thorn",
    "Wanderer",
];

const COLORS: [&[&str]; 8] = [
    &["W"],
    &["U"],
    &["B"],
    &["R"],
    &["G"],
    &[],
    &["W", "U"],
    &["R", "G"],
];

fn texts(texts: &[&str]) -> Value {
    Value::Texts(texts.iter().map(|text| (*text).to_owned()).collect())
}

/// The `k`th printing: an item's fields, which about three printings share, and its own.
fn printing(k: usize) -> Row {
    let item = k / 3;
    let rules: Vec<&str> = (0..1 + item % 3)
        .map(|line| RULES[(item * 5 + line * 7) % RULES.len()])
        .collect();
    let name = format!(
        "{} {}",
        WORDS[item % WORDS.len()],
        WORDS[(item / WORDS.len()) % WORDS.len()]
    );
    let fields = HashMap::from([
        ("name".to_owned(), texts(&[&name, "Nom traduit"])),
        (
            "type".to_owned(),
            Value::Text(TYPES[item % TYPES.len()].to_owned()),
        ),
        ("text".to_owned(), Value::Text(rules.join("\n"))),
        ("colors".to_owned(), texts(COLORS[item % COLORS.len()])),
        (
            "color_identity".to_owned(),
            texts(COLORS[item % COLORS.len()]),
        ),
        (
            "mana_value".to_owned(),
            Value::Integer(i64::try_from(item % 8).unwrap()),
        ),
        (
            "rarity".to_owned(),
            Value::Text(["common", "uncommon", "rare", "mythic"][item % 4].to_owned()),
        ),
        ("set".to_owned(), Value::Text(format!("s{:03}", k % 300))),
        ("number".to_owned(), Value::Text(format!("{:03}", k % 400))),
        ("lang".to_owned(), Value::Text("en".to_owned())),
        ("finishes".to_owned(), texts(&["nonfoil", "foil"])),
        ("tags".to_owned(), texts(&["made-up"])),
        (
            "legalities".to_owned(),
            Value::Map(HashMap::from([
                ("modern".to_owned(), "legal".to_owned()),
                ("vintage".to_owned(), "legal".to_owned()),
            ])),
        ),
        (
            "prices".to_owned(),
            Value::Map(HashMap::from([(
                "usd".to_owned(),
                format!("{}.{:02}", k % 40, k % 100),
            )])),
        ),
    ]);
    Row {
        id: format!("p{k:06}"),
        fields,
    }
}

/// A dataset of rows alone, with no names or products.
fn dataset(rows: Vec<Row>) -> SearchDataset {
    SearchDataset {
        stamp: Stamp::new(None),
        rows,
        names: Vec::new(),
        products: Vec::new(),
        collectible: Vec::new(),
    }
}

fn search(criterion: &mut Criterion) {
    let rows: Vec<Row> = (0..ROWS).map(printing).collect();
    let mut group = criterion.benchmark_group("search");
    group
        .sampling_mode(SamplingMode::Flat)
        .sample_size(10)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(5))
        .throughput(Throughput::Elements(ROWS as u64));
    group.bench_function("build the index", |bench| {
        bench.iter_batched(
            || rows.clone(),
            |rows| SearchIndex::new("mtg", dataset(rows)),
            BatchSize::LargeInput,
        );
    });
    let index = SearchIndex::new("mtg", dataset(rows.clone()));
    for text in QUERIES {
        let query = parse("mtg", text).expect("the search reads");
        group.bench_function(BenchmarkId::new("rows as given", text), |bench| {
            bench.iter(|| {
                rows.iter()
                    .filter(|row| query.matches(black_box(row)))
                    .count()
            });
        });
        group.bench_function(BenchmarkId::new("index", text), |bench| {
            bench.iter(|| index.search(black_box(text)));
        });
    }
    group.finish();
}

/// What folding one text costs, for text with and without characters beyond ASCII.
fn fold(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("fold");
    for (case, text) in [
        ("ascii rules text", RULES[1]),
        ("rules text with a dash", RULES[7]),
        ("ascii name", "Lightning Bolt"),
    ] {
        group.bench_function(case, |bench| {
            bench.iter(|| riffle_core_names::fold(black_box(text)));
        });
    }
    group.finish();
}

criterion_group!(benches, search, fold);
criterion_main!(benches);
