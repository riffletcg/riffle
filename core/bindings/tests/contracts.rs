//! The contract vectors, run through the functions every binding exports.
//!
//! Every vector file is run, and each vector's results are written as the core writes them,
//! checked against their definitions in the results schema, and compared, without their
//! stamps, with the vector's `expected`. The lines are also written to
//! `target/contracts/rust/`, one file for each file of the contracts, where each binding's
//! run of the same files is compared with them byte for byte.
//!
//! An account's keys are made here, sealed by every method, and written as vectors to
//! `target/contracts/sealed/rust.jsonl`. Every file in that folder is opened here, so that
//! what one binding sealed is opened through the others once each has run.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use riffle_core::{ResampledMatchups, SearchIndex};
use riffle_core_api::{
    AcceptedChange, Answer, AnswerKind, CardGroup, CardPicture, Cost, Imported, IndexEntry,
    IndexSpec, Keyring, ListText, Look, Moment, NameRow, NamedItem, Opened, Operation,
    PassphraseWrap, ProductRow, PullKind, Pulled, Row, Source, SpaceKey, TableRow, from_json,
    to_json,
};
use serde_json::value::RawValue;
use serde_json::{Value, json};

fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../contracts")
}

fn read(path: &str) -> String {
    let path = contracts().join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn read_json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn vectors(file: &str) -> Vec<Value> {
    let lines = read(file);
    let vector =
        |line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{file}: {error}"));
    lines.lines().map(vector).collect()
}

/// The folder the runs of the contracts write to, for one run to be held against another.
fn out() -> PathBuf {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/contracts");
    fs::create_dir_all(out.join("sealed")).unwrap();
    out
}

/// Write the lines of results a contract file gave, under the file's own path.
fn record(file: &str, lines: &[String]) {
    let path = out().join("rust").join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(path, text).unwrap();
}

fn blessing() -> bool {
    std::env::var_os("RIFFLE_BLESS").is_some()
}

/// A JSON object's members as its text has them: in its own order, each value as written.
struct Members(Vec<(String, Box<RawValue>)>);

impl<'de> serde::Deserialize<'de> for Members {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Members;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Members, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }
        deserializer.deserialize_map(Visitor)
    }
}

/// An object's text with its `expected` member replaced, every other member as it was
/// written and in its place. `indent` is the indentation of a member in an object written
/// one member to a line, or `None` for an object written on one line.
fn with_expected(text: &str, expected: &Value, indent: Option<&str>) -> String {
    let Members(members) = serde_json::from_str(text).unwrap();
    let member = |(key, value): &(String, Box<RawValue>)| {
        let value = match (key.as_str(), indent) {
            ("expected", None) => expected.to_string(),
            ("expected", Some(indent)) => serde_json::to_string_pretty(expected)
                .unwrap()
                .replace('\n', &format!("\n{indent}")),
            _ => value.get().to_owned(),
        };
        let key = serde_json::to_string(key).unwrap();
        match indent {
            None => format!("{key}:{value}"),
            Some(indent) => format!("{indent}{key}: {value}"),
        }
    };
    let members: Vec<String> = members.iter().map(member).collect();
    match indent {
        None => format!("{{{}}}", members.join(",")),
        Some(_) => format!("{{\n{}\n}}", members.join(",\n")),
    }
}

/// Check that an instance fits a schema file, or one of the file's definitions.
fn assert_fits(file: &str, definition: Option<&str>, instance: &Value) {
    let mut schema = read_json(file);
    if let Some(definition) = definition {
        schema["$ref"] = json!(format!("#/$defs/{definition}"));
    }
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(instance)
        .map(|error| error.to_string())
        .collect();
    assert!(
        errors.is_empty(),
        "{instance} does not fit {file}: {errors:?}"
    );
}

/// A result as the core writes it, checked against its definition in the results schema
/// and, when it has one, for the core's version in its stamp.
fn written<T: serde::Serialize>(definition: &str, result: &T) -> String {
    let text = to_json(result);
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_fits("results/schema.json", Some(definition), &value);
    if let Some(stamp) = value.get("stamp") {
        assert_eq!(stamp["core_version"], riffle_core::version());
    }
    text
}

/// The results of one vector that gives several, as one line: a JSON array of each as the
/// core wrote it.
fn together(results: &[String]) -> String {
    format!("[{}]", results.join(","))
}

/// A line of results as the vectors hold it: without the stamp of each result, so that a
/// vector does not change with the core's version.
fn unstamped(line: &str) -> Value {
    let mut value: Value = serde_json::from_str(line).unwrap();
    let unstamp = |result: &mut Value| {
        if let Some(result) = result.as_object_mut() {
            result.remove("stamp");
        }
    };
    match &mut value {
        Value::Array(results) => results.iter_mut().for_each(unstamp),
        result => unstamp(result),
    }
    value
}

/// Answer every vector of a file and compare its results with its `expected`.
///
/// With `RIFFLE_BLESS` set, each vector whose `expected` differs from its answer has it
/// rewritten from the answer, for a reviewer to read before it is kept. Every other line,
/// and every other member of a rewritten line, stays as it was written; a file with no
/// change is not written.
fn run(file: &str, answer: Answering) {
    let vectors = vectors(file);
    let lines: Vec<String> = vectors.iter().map(answer).collect();
    record(file, &lines);
    if blessing() {
        let text = read(file);
        let mut changed = false;
        let mut blessed = String::new();
        for ((line, vector), answered) in text.lines().zip(&vectors).zip(&lines) {
            let answered = unstamped(answered);
            if answered == vector["expected"] {
                blessed.push_str(line);
            } else {
                changed = true;
                blessed.push_str(&with_expected(line, &answered, None));
            }
            blessed.push('\n');
        }
        if changed {
            fs::write(contracts().join(file), blessed).unwrap();
        }
        return;
    }
    for (number, (vector, answered)) in vectors.iter().zip(&lines).enumerate() {
        let (line, name) = (number + 1, &vector["name"]);
        assert_eq!(
            unstamped(answered),
            vector["expected"],
            "{file}, line {line}: {name}"
        );
    }
}

/// Compare the results of a contract file that holds one document with its `expected`, the
/// results without their stamps in order, and write the lines. With `RIFFLE_BLESS` set, a
/// document that expects something else has its `expected` written from the results.
fn run_document(file: &str, lines: &[String]) {
    record(file, lines);
    let expected = Value::Array(lines.iter().map(|line| unstamped(line)).collect());
    if blessing() {
        if expected != read_json(file)["expected"] {
            let text = with_expected(&read(file), &expected, Some("  "));
            fs::write(contracts().join(file), text + "\n").unwrap();
        }
    } else {
        assert_eq!(expected, read_json(file)["expected"], "{file}");
    }
}

fn text(vector: &Value, key: &str) -> String {
    let text = vector[key].as_str();
    text.unwrap_or_else(|| panic!("no text {key} in {vector}"))
        .to_owned()
}

fn number(vector: &Value, key: &str) -> u32 {
    let number = vector[key]
        .as_u64()
        .and_then(|number| u32::try_from(number).ok());
    number.unwrap_or_else(|| panic!("no number {key} in {vector}"))
}

/// The currency a vector names for a file's prices, if any.
fn currency(vector: &Value) -> Option<String> {
    vector["currency"].as_str().map(str::to_owned)
}

fn typed<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    from_json(&value.to_string()).unwrap_or_else(|error| panic!("{value}: {error}"))
}

/// A game's fixture release: names, products, and rows. A game with no fixture has none.
fn fixture(game: &str) -> (Vec<NameRow>, Vec<ProductRow>, Vec<Row>) {
    let path = format!("fixtures/{game}.json");
    if !contracts().join(&path).exists() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let fixture = read_json(&path);
    (
        typed(&fixture["names"]),
        typed(&fixture["products"]),
        typed(&fixture["rows"]),
    )
}

/// The rows of one of a vector's search tables.
fn table(vector: &Value, key: &str) -> Vec<TableRow> {
    typed(&vector[key])
}

fn parse(vector: &Value) -> ListText {
    riffle_core::parse_list(text(vector, "game"), text(vector, "input"))
}

/// How a vector is answered: with the line of results the core writes for it.
type Answering = fn(&Value) -> String;

/// Every vector file, and how each of its vectors is answered.
const VECTORS: &[(&str, Answering)] = &[
    ("crypto/vectors.jsonl", |vector| {
        if text(vector, "function") == "wrap_by_passphrase" {
            written("passphrase_wrap", &wrapped(&vector["arguments"]))
        } else {
            written("opened", &open(vector))
        }
    }),
    ("format/vectors.jsonl", checked),
    ("list-text/resolve.jsonl", resolved),
    ("list-text/vectors.jsonl", |vector| {
        written("list_text", &parse(vector))
    }),
    ("math/vectors.jsonl", mathematics),
    ("measures/vectors.jsonl", measured),
    ("messages/vectors.jsonl", |vector| {
        let words = riffle_core::message(typed(&vector["problem"]), text(vector, "language"));
        serde_json::to_string(&words).unwrap()
    }),
    ("names/vectors.jsonl", normalized),
    ("pairings/vectors.jsonl", paired),
    ("query/check.jsonl", |vector| {
        let check = riffle_core::check_query(text(vector, "game"), text(vector, "query"));
        written("query_check", &check)
    }),
    ("query/dataset.jsonl", joined),
    ("query/order.jsonl", ordered),
    ("query/text.jsonl", |vector| {
        let found = riffle_core::search_text(text(vector, "search"), typed(&vector["entries"]));
        written("text_found", &found)
    }),
    ("query/vectors.jsonl", searched),
    ("recognition/calibration.jsonl", |vector| {
        written(
            "calibration",
            &riffle_core::calibrate(typed(&vector["probes"])),
        )
    }),
    ("recognition/photos.jsonl", photographed),
    ("recognition/printed-text.jsonl", |vector| {
        let read = riffle_core::read_printed(text(vector, "game"), typed(&vector["lines"]));
        written("printed", &read)
    }),
    ("recognition/stack.jsonl", stacked),
    ("recognition/vectors.jsonl", scanned),
    ("scan/imports.jsonl", imported),
    ("scan/vectors.jsonl", saved_cards),
    ("sync/apply-all.jsonl", applied_all),
];

/// The vector files in the contracts, by their paths from the folder.
fn vector_files() -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    let mut folders = vec![contracts()];
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
        {
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "jsonl")
            {
                let relative = path.strip_prefix(contracts()).unwrap();
                files.insert(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files
}

#[test]
fn every_vector_file_gives_the_results_it_expects() {
    let run_here: BTreeSet<String> = VECTORS.iter().map(|(file, _)| file.to_string()).collect();
    assert_eq!(run_here, vector_files(), "every vector file is run");
    // The scans read an index opened from its file, the photographs one given as bytes.
    let path = contracts().join("recognition/fixture.index");
    let opened = riffle_core::open_index("contract".to_owned(), path.display().to_string());
    assert_eq!((opened.problems.len(), opened.entries), (0, 7));
    let loaded = riffle_core::load_index("fixture".to_owned(), fixture_index());
    assert_eq!(
        written("index_info", &opened),
        written("index_info", &loaded)
    );
    for (file, answer) in VECTORS {
        run(file, *answer);
    }
    assert!(riffle_core::unload_index("contract".to_owned()));
    assert!(riffle_core::unload_index("fixture".to_owned()));
}

#[test]
fn a_read_list_survives_its_own_json() {
    for vector in vectors("list-text/vectors.jsonl") {
        let list = parse(&vector);
        let json = riffle_core::list_text_to_json(list.clone());
        assert_eq!(
            from_json::<ListText>(&json).unwrap(),
            list,
            "{}",
            vector["name"]
        );
    }
}

/// The release a vector is matched against, as an index of it and as the names and
/// products a host gives the one-shot function. The release is the game's fixture, or the
/// tables the vector gives, which an index built from them joins: the function is then given
/// the names and products of the items the joined dataset names collectible, as a host
/// gives them.
fn release(vector: &Value) -> (SearchIndex, Vec<NameRow>, Vec<ProductRow>) {
    let game = text(vector, "game");
    let release = Some("fixture".to_owned());
    if vector.get("items").is_some() {
        let index = SearchIndex::from_tables(
            game,
            release,
            table(vector, "items"),
            table(vector, "printings"),
            table(vector, "names"),
        );
        let dataset = index.dataset();
        let listed: BTreeSet<String> = dataset.collectible.into_iter().collect();
        let names = dataset.names.into_iter();
        let names = names
            .filter(|name| listed.contains(&name.item_id))
            .collect();
        let products = dataset.products.into_iter();
        let products = (products.filter(|product| listed.contains(&product.item_id))).collect();
        (index, names, products)
    } else {
        let (names, products, rows) = fixture(&game);
        let index = SearchIndex::new(game, release, rows, names.clone(), products.clone());
        (index, names, products)
    }
}

/// Resolve a vector's list with the function and with an index of the same release, which
/// agree.
fn resolved(vector: &Value) -> String {
    let (index, names, products) = release(vector);
    let mut list = parse(vector);
    // A host that already holds an identifier for a line gives it to the resolver.
    if let Some(ids) = vector["external_ids"].as_array() {
        for (entry, id) in list.entries.iter_mut().zip(ids) {
            entry.external_id = id.as_str().map(str::to_owned);
        }
    }
    let by_index = written("resolved_list", &index.resolve_list(list.clone()));
    let release = Some("fixture".to_owned());
    let once = riffle_core::resolve_list(list, names, products, release);
    assert_eq!(
        by_index,
        written("resolved_list", &once),
        "{}",
        vector["name"]
    );
    by_index
}

fn checked(vector: &Value) -> String {
    let (names, products, rows) = fixture(&text(vector, "game"));
    let document = match &vector["format"] {
        Value::String(example) => read(&format!("format/examples/{example}.json")),
        document => document.to_string(),
    };
    let list = riffle_core::resolve_list(parse(vector), names, products, None);
    let market = text(vector, "market");
    written(
        "check",
        &riffle_core::check_list(list, document, rows, market, None),
    )
}

#[test]
fn every_example_format_fits_the_schema_and_is_read() {
    let examples = fs::read_dir(contracts().join("format/examples")).unwrap();
    let mut read_any = false;
    for example in examples.map(|entry| entry.unwrap().path()) {
        let document = fs::read_to_string(&example).unwrap();
        let instance = serde_json::from_str(&document).unwrap();
        assert_fits("format/format.schema.json", None, &instance);
        let prepared = riffle_core_lists::format::read(&document);
        assert!(prepared.is_ok(), "{}: {prepared:?}", example.display());
        read_any = true;
    }
    assert!(read_any, "no example formats were found");
}

/// Each game's search index, built once from its fixture for every search vector of the game.
fn search_index(game: &str) -> &'static SearchIndex {
    static INDEXES: OnceLock<HashMap<String, SearchIndex>> = OnceLock::new();
    let indexes = INDEXES.get_or_init(|| {
        let searches = vectors("query/vectors.jsonl");
        let games: BTreeSet<String> = searches.iter().map(|v| text(v, "game")).collect();
        let built = games.into_iter().map(|game| {
            let (names, products, rows) = fixture(&game);
            let index = SearchIndex::new(game.clone(), None, rows, names, products);
            (game, index)
        });
        built.collect()
    });
    &indexes[game]
}

/// Answer a search vector with the game's index and with the one-shot search, which agree.
fn searched(vector: &Value) -> String {
    let (game, query) = (text(vector, "game"), text(vector, "query"));
    let by_index = written("matches", &search_index(&game).search(query.clone()));
    let (_, _, rows) = fixture(&game);
    let once = riffle_core::search(game, query, rows, None);
    assert_eq!(by_index, written("matches", &once));
    by_index
}

/// Order a vector's items with the one-shot function and with an index of them, which agree.
fn ordered(vector: &Value) -> String {
    let asked = vector["asked"].as_str().map(str::to_owned);
    let items: Vec<NamedItem> = typed(&vector["items"]);
    let plain = written(
        "ordered",
        &riffle_core::order_items(asked.clone(), items.clone()),
    );
    let rows = items.iter().map(|item| Row {
        id: item.id.clone(),
        fields: HashMap::new(),
    });
    let names = items.iter().map(|item| NameRow {
        item_id: item.id.clone(),
        name: item.name.clone(),
        qualifier: None,
    });
    let index = SearchIndex::new(
        "mtg".to_owned(),
        None,
        rows.collect(),
        names.collect(),
        vec![],
    );
    let ids = items.into_iter().map(|item| item.id).collect();
    assert_eq!(written("ordered", &index.order_items(asked, ids)), plain);
    plain
}

/// Join a vector's tables with the one-shot function and with an index built from them,
/// which gives back the same dataset.
fn joined(vector: &Value) -> String {
    let game = text(vector, "game");
    let dataset = riffle_core::search_dataset(
        game.clone(),
        None,
        table(vector, "items"),
        table(vector, "printings"),
        table(vector, "names"),
    );
    let index = SearchIndex::from_tables(
        game,
        None,
        table(vector, "items"),
        table(vector, "printings"),
        table(vector, "names"),
    );
    let plain = written("search_dataset", &dataset);
    assert_eq!(written("search_dataset", &index.dataset()), plain);
    plain
}

fn saved_cards(vector: &Value) -> String {
    match text(vector, "function").as_str() {
        "collection_csv" => written(
            "file_text",
            &riffle_core::collection_csv(typed(&vector["lots"])),
        ),
        "scan_trace_csv" => written(
            "file_text",
            &riffle_core::scan_trace_csv(typed(&vector["scans"])),
        ),
        "printings_file" => written(
            "file_text",
            &riffle_core::printings_file(typed(&vector["printings"])),
        ),
        "printing_choices" => written(
            "printing_choices",
            &riffle_core::printing_choices(text(vector, "game")),
        ),
        "read_printings" => written(
            "printings",
            &riffle_core::read_printings(text(vector, "game"), text(vector, "text")),
        ),
        "read_collection" => written(
            "collection",
            &riffle_core::read_collection(text(vector, "text"), currency(vector)),
        ),
        "match_collection" => matched(vector),
        "is_same_printing" => {
            let same = riffle_core::is_same_printing(typed(&vector["a"]), typed(&vector["b"]));
            serde_json::to_string(&same).unwrap()
        }
        "is_same_holding" => {
            let same = riffle_core::is_same_holding(typed(&vector["a"]), typed(&vector["b"]));
            serde_json::to_string(&same).unwrap()
        }
        "index_from_printings" => {
            let printings = typed(&vector["printings"]);
            let index = SearchIndex::from_printings(text(vector, "game"), None, printings);
            written("search_dataset", &index.dataset())
        }
        function => panic!("no function {function}"),
    }
}

/// Match a vector's collection with the function and with an index of the same release,
/// which agree.
fn matched(vector: &Value) -> String {
    let (index, names, products) = release(vector);
    let collection = riffle_core::read_collection(text(vector, "text"), currency(vector));
    let by_index = written("resolved_list", &index.match_collection(collection.clone()));
    let release = Some("fixture".to_owned());
    let game = text(vector, "game");
    let once = riffle_core::match_collection(collection, game, names, products, release);
    assert_eq!(
        by_index,
        written("resolved_list", &once),
        "{}",
        vector["name"]
    );
    by_index
}

fn measured(vector: &Value) -> String {
    match text(vector, "function").as_str() {
        "list_swaps" => written("swaps", &riffle_core::list_swaps(typed(&vector["zones"]))),
        "list_shape" => written("shape", &riffle_core::list_shape(typed(&vector["cards"]))),
        "shape_distance" => {
            let (a, b) = (typed(&vector["a"]), typed(&vector["b"]));
            written("distance", &riffle_core::shape_distance(a, b))
        }
        function => panic!("no function {function}"),
    }
}

fn paired(vector: &Value) -> String {
    let game = || text(vector, "game");
    let event = || (typed(&vector["players"]), typed(&vector["tables"]));
    // Standings and pairing read the game's own scoring, as a host does.
    let scored = || {
        let scoring = riffle_core::scoring(game()).scoring;
        (scoring.expect("a known game"), number(vector, "seed"))
    };
    match text(vector, "function").as_str() {
        "scoring" => written("game_scoring", &riffle_core::scoring(game())),
        "recommended_plan" => {
            let draft = vector["draft_playoff"].as_bool().unwrap_or_default();
            let plan = riffle_core::recommended_plan(game(), number(vector, "players"), draft);
            written("event_plan", &plan)
        }
        "pair_round" => {
            let ((players, tables), (scoring, seed)) = (event(), scored());
            written(
                "round",
                &riffle_core::pair_round(players, tables, scoring, seed),
            )
        }
        "standings" => {
            let ((players, tables), (scoring, seed)) = (event(), scored());
            written(
                "standings",
                &riffle_core::standings(players, tables, scoring, seed),
            )
        }
        "cut_odds" => {
            let (players, tables) = event();
            let odds = riffle_core::cut_odds(players, tables, typed(&vector["projection"]));
            written("cut_odds", &odds)
        }
        function => panic!("no function {function}"),
    }
}

fn normalized(vector: &Value) -> String {
    let input = text(vector, "input");
    let normal = match text(vector, "form").as_str() {
        "fold" => riffle_core::fold_name(input),
        "seed" => riffle_core::seed_name(input),
        "handle" => riffle_core::normalize_handle(input),
        form => panic!("no form {form}"),
    };
    written("normalized", &normal)
}

fn mathematics(vector: &Value) -> String {
    let population = || number(vector, "population");
    let (successes, draws) = (|| number(vector, "successes"), || number(vector, "draws"));
    match text(vector, "function").as_str() {
        "cards_seen" => {
            let on_the_play = vector["on_the_play"].as_bool().unwrap();
            let seen = riffle_core::cards_seen(
                number(vector, "hand"),
                number(vector, "turn"),
                on_the_play,
            );
            written("cards_seen", &seen)
        }
        "draw" => {
            let wanted = number(vector, "wanted");
            written(
                "odds",
                &riffle_core::draw(population(), successes(), draws(), wanted),
            )
        }
        "draw_table" => written(
            "distribution",
            &riffle_core::draw_table(population(), successes(), draws()),
        ),
        "draw_groups" => {
            let groups: Vec<CardGroup> = typed(&vector["groups"]);
            written(
                "chance",
                &riffle_core::draw_groups(population(), groups, draws()),
            )
        }
        "mulligans" => {
            let looks: Vec<Look> = typed(&vector["looks"]);
            let wanted = number(vector, "wanted");
            written(
                "mulligans",
                &riffle_core::mulligans(population(), wanted, looks),
            )
        }
        "castable" => {
            let sources: Vec<Source> = typed(&vector["sources"]);
            let cost: Cost = typed(&vector["cost"]);
            let seen = number(vector, "seen");
            written(
                "castability",
                &riffle_core::castable(population(), sources, cost, seen),
            )
        }
        "wilson" => {
            let count = |key| vector[key].as_u64().unwrap();
            written(
                "proportion",
                &riffle_core::wilson(count("successes"), count("n")),
            )
        }
        "mana_cost" => written("mana_cost", &riffle_core::mana_cost(text(vector, "text"))),
        "bootstrap" => written("bootstrap", &riffle_core::bootstrap()),
        "expected_win_rate" => weighed(vector, &resampled(vector), &vector["field"]),
        "resampled_matchups" => {
            let resampled = resampled(vector);
            let fields = vector["fields"].as_array().unwrap();
            let results: Vec<String> = (fields.iter())
                .map(|field| weighed(vector, &resampled, field))
                .collect();
            together(&results)
        }
        "ledger_gains" => written(
            "gains",
            &riffle_core::ledger_gains(typed(&vector["transactions"])),
        ),
        function => panic!("no function {function}"),
    }
}

/// A vector's matches resampled once.
fn resampled(vector: &Value) -> ResampledMatchups {
    ResampledMatchups::new(text(vector, "archetype"), typed(&vector["matchups"]))
}

/// The win rate an archetype can expect against a field, from its resampled matches, which
/// must be what `expected_win_rate` gives for the same matches and field.
fn weighed(vector: &Value, resampled: &ResampledMatchups, field: &Value) -> String {
    let by_resampled = written(
        "expected_win_rate",
        &resampled.expected_win_rate(typed(field)),
    );
    let once = riffle_core::expected_win_rate(
        text(vector, "archetype"),
        typed(&vector["matchups"]),
        typed(field),
    );
    assert_eq!(by_resampled, written("expected_win_rate", &once));
    by_resampled
}

/// The fixture index, built from its entries as any host builds one.
fn fixture_index() -> Vec<u8> {
    let fixture = read_json("recognition/index.json");
    let spec: IndexSpec = typed(&fixture["spec"]);
    let entries: Vec<IndexEntry> = typed(&fixture["entries"]);
    let built = riffle_core::build_index(spec, entries);
    assert_eq!(built.problems, Vec::new());
    record("recognition/index.json", &[written("built_index", &built)]);
    built.bytes
}

#[test]
fn the_fixture_index_is_written_byte_for_byte() {
    let file = contracts().join("recognition/fixture.index");
    if blessing() && fs::read(&file).ok() != Some(fixture_index()) {
        fs::write(&file, fixture_index()).unwrap();
    }
    assert_eq!(fixture_index(), fs::read(&file).unwrap());
}

fn scanned(vector: &Value) -> String {
    let (signals, settings) = (typed(&vector["signals"]), typed(&vector["settings"]));
    let scan = riffle_core::recognize(
        "contract".to_owned(),
        text(vector, "fingerprint"),
        signals,
        settings,
    );
    written("scan", &scan)
}

fn photographed(vector: &Value) -> String {
    let picture = || text(vector, "picture").into_bytes();
    let reading = match text(vector, "function").as_str() {
        "fingerprint_picture" => {
            riffle_core::fingerprint_picture(text(vector, "method"), picture())
        }
        "read_photo" => {
            riffle_core::read_photo(text(vector, "index"), picture(), typed(&vector["lines"]))
        }
        "fingerprint_card" => riffle_core::fingerprint_card(text(vector, "method"), card(vector)),
        "read_card" => {
            riffle_core::read_card(text(vector, "index"), card(vector), typed(&vector["lines"]))
        }
        function => panic!("no function {function}"),
    };
    written("photo_reading", &reading)
}

/// A vector's card: its picture's pixels, read from the file it names beside the vectors,
/// and its corners.
fn card(vector: &Value) -> CardPicture {
    let card = &vector["card"];
    let pixels = fs::read(contracts().join("recognition").join(text(card, "pixels"))).unwrap();
    CardPicture {
        width: number(card, "width"),
        height: number(card, "height"),
        pixels,
        corners: typed(&card["corners"]),
    }
}

/// A stack's count from its start and after each frame.
fn stacked(vector: &Value) -> String {
    let mut count = riffle_core::start_stack(number(vector, "steady_frames"));
    let mut counts = vec![written("stack_count", &count)];
    for frame in vector["frames"].as_array().unwrap() {
        let offered = frame["offered"].as_str().map(str::to_owned);
        count = if frame["tap"] == json!(true) {
            riffle_core::tap_frame(count, offered)
        } else {
            riffle_core::see_frame(count, frame["card"].as_bool().unwrap(), offered)
        };
        counts.push(written("stack_count", &count));
    }
    together(&counts)
}

/// Open what a vector seals, through the function it names.
fn open(vector: &Value) -> Opened {
    let arguments = &vector["arguments"];
    let argument = |key| text(arguments, key);
    match text(vector, "function").as_str() {
        "unlock_by_recovery" => riffle_core::unlock_by_recovery(
            argument("user_id"),
            argument("key_id"),
            argument("wrapped"),
            argument("words"),
        ),
        "recovery_words" => riffle_core::recovery_words(
            argument("user_id"),
            argument("key_id"),
            argument("master_key"),
            argument("recovery_wrapped_by_master"),
        ),
        "unlock_by_prf" => riffle_core::unlock_by_prf(
            argument("user_id"),
            argument("key_id"),
            argument("wrapped"),
            argument("prf_output"),
            argument("credential_id"),
        ),
        "unlock_by_passphrase" => riffle_core::unlock_by_passphrase(
            argument("user_id"),
            argument("key_id"),
            argument("wrapped"),
            typed(&arguments["kdf_params"]),
            argument("passphrase"),
        ),
        "unlock_by_approval" => riffle_core::unlock_by_approval(
            argument("user_id"),
            argument("request_id"),
            argument("approval"),
            argument("device_secret_key"),
        ),
        "unwrap_space_key" => riffle_core::unwrap_space_key(
            argument("space_id"),
            argument("key_id"),
            argument("master_key"),
            argument("wrapped"),
        ),
        "decrypt_row" => riffle_core::decrypt_row(
            typed(&arguments["keys"]),
            argument("key_id"),
            argument("space_id"),
            argument("row_id"),
            number(arguments, "version"),
            argument("ciphertext"),
        ),
        function => panic!("no function {function}"),
    }
}

/// Wrap a master key by a passphrase. The wrap is new each time, so only a refusal is a vector.
fn wrapped(arguments: &Value) -> PassphraseWrap {
    let argument = |key| text(arguments, key);
    riffle_core::wrap_by_passphrase(
        argument("user_id"),
        argument("key_id"),
        argument("master_key"),
        argument("passphrase"),
    )
}

/// Make an account's keys here and seal each of them, as vectors any binding can open.
fn sealed_here() -> Vec<Value> {
    let name = |part: &str| format!("{part}, made by rust");
    let (user, space, row, request) = (name("user"), name("space"), name("row"), name("request"));
    let account = riffle_core::new_account(user.clone());
    written("new_account", &account);
    let (master, keys) = (account.master_key.unwrap(), account.keys.unwrap());
    let key_id = keys.key_id;

    let prf = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
    let by_prf = riffle_core::wrap_by_prf(
        user.clone(),
        key_id.clone(),
        master.clone(),
        prf.to_owned(),
        "credential".to_owned(),
    );
    written("sealed", &by_prf);
    let passphrase = name("a passphrase");
    let by_passphrase = riffle_core::wrap_by_passphrase(
        user.clone(),
        key_id.clone(),
        master.clone(),
        passphrase.clone(),
    );
    written("passphrase_wrap", &by_passphrase);
    let device = riffle_core::new_device_keys();
    written("device_keys", &device);
    let approval = riffle_core::approve_device(
        user.clone(),
        request.clone(),
        master.clone(),
        device.public_key.unwrap(),
    );
    let made = riffle_core::new_space_key(space.clone(), master.clone());
    written("new_space_key", &made);
    let space_key = made.key.unwrap();
    let contents = r#"{"sealed_by":"rust"}"#;
    let sealed_row = riffle_core::encrypt_row(
        space_key.clone(),
        space.clone(),
        row.clone(),
        3,
        contents.to_owned(),
    );

    let sealed = [
        (
            "unlock_by_recovery",
            json!({
                "user_id": user, "key_id": key_id, "wrapped": keys.wrapped_by_recovery,
                "words": account.recovery_words,
            }),
            &master,
        ),
        (
            "unlock_by_prf",
            json!({
                "user_id": user, "key_id": key_id, "wrapped": by_prf.sealed,
                "prf_output": prf, "credential_id": "credential",
            }),
            &master,
        ),
        (
            "unlock_by_passphrase",
            json!({
                "user_id": user, "key_id": key_id, "wrapped": by_passphrase.sealed,
                "kdf_params": by_passphrase.kdf_params, "passphrase": passphrase,
            }),
            &master,
        ),
        (
            "unlock_by_approval",
            json!({
                "user_id": user, "request_id": request, "approval": approval.sealed,
                "device_secret_key": device.secret_key,
            }),
            &master,
        ),
        (
            "unwrap_space_key",
            json!({
                "space_id": space, "key_id": space_key.key_id, "master_key": master,
                "wrapped": made.wrapped_by_master,
            }),
            &space_key.key,
        ),
        (
            "decrypt_row",
            json!({
                "keys": [space_key], "key_id": space_key.key_id, "space_id": space,
                "row_id": row, "version": 3, "ciphertext": sealed_row.sealed,
            }),
            &contents.to_owned(),
        ),
    ];
    let vector = |(function, arguments, opened): &(&str, Value, &String)| json!({"function": function, "arguments": arguments, "expected": {"opened": opened}});
    sealed.iter().map(vector).collect()
}

#[test]
fn what_any_binding_sealed_opens_here() {
    let folder = out().join("sealed");
    let lines: String = sealed_here()
        .iter()
        .map(|vector| format!("{vector}\n"))
        .collect();
    fs::write(folder.join("rust.jsonl"), lines).unwrap();

    for file in fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
    {
        for line in fs::read_to_string(&file).unwrap().lines() {
            let vector: Value = serde_json::from_str(line).unwrap();
            assert_eq!(
                unstamped(&written("opened", &open(&vector))),
                vector["expected"],
                "{}, sealed in {}",
                vector["function"],
                file.display()
            );
        }
    }
}

#[test]
fn the_sample_arena_log_is_read_as_the_contract_says() {
    let file = "imports/arena/sample.json";
    let log = fs::read(contracts().join("imports/arena/sample.log")).unwrap();
    let read = written("game_log", &riffle_core::parse_arena_log(log));
    record(file, std::slice::from_ref(&read));
    if blessing() && unstamped(&read) != read_json(file) {
        let text = serde_json::to_string_pretty(&unstamped(&read)).unwrap();
        fs::write(contracts().join(file), text + "\n").unwrap();
    } else {
        assert_eq!(unstamped(&read), read_json(file));
    }
}

/// An operation as a device applies it, from a vector's object of it.
fn operation(held: &Value) -> Operation {
    Operation {
        entity: text(held, "entity"),
        row_id: held["row_id"].as_str().map(str::to_owned),
        operation: text(held, "operation"),
        fields: held["fields"].to_string(),
    }
}

/// A database for one test, by a name of its own, with none of an earlier run's rows.
fn database(name: &str) -> String {
    let database = out().join(name).to_string_lossy().into_owned();
    riffle_core::sync_sign_out(database.clone());
    database
}

/// Apply a vector's operations together, then each of its `then` alone, and read the rows of
/// its entity and where the device stands after.
fn applied_all(vector: &Value) -> String {
    let path = database("apply-all-rust.db");
    let database = || path.clone();
    riffle_core::sync_begin(database(), text(vector, "space_id"));
    let operations = vector["operations"].as_array().unwrap();
    let operations = operations.iter().map(operation).collect();
    let mut lines = vec![written(
        "applied_all",
        &riffle_core::sync_apply_all(database(), operations),
    )];
    for alone in vector["then"].as_array().into_iter().flatten() {
        let applied = riffle_core::sync_apply(database(), operation(alone));
        lines.push(written("applied", &applied));
    }
    let rows = riffle_core::sync_rows(database(), text(vector, "entity"));
    lines.push(written("rows", &rows));
    lines.push(written("progress", &riffle_core::sync_status(database())));
    riffle_core::sync_sign_out(database());
    together(&lines)
}

/// Run a vector's steps of a collection import on a database of its own, each on the import
/// the first step made, and read the rows of the import's kinds after. Each step is taken
/// twice, on two databases: by the function and by an index of the same release, which
/// agree. A step that names no release is matched against none. A step that counts or moves
/// a lot's copies, or reads the gains, has no method of the index, and calls the function on
/// both.
fn imported(vector: &Value) -> String {
    let paths = [
        database("imports-rust.db"),
        database("imports-rust-index.db"),
    ];
    let steps = vector["steps"].as_array().unwrap();
    for path in &paths {
        let opened = riffle_core::scan_open(
            path.clone(),
            text(vector, "space_id"),
            typed(&steps[0]["at"]),
        );
        assert_eq!(opened.problems, Vec::new());
    }
    let [once_path, index_path] = paths.clone();
    let game = text(vector, "game");
    let (index, names, products) = release(vector);
    let none = SearchIndex::new(game.clone(), None, Vec::new(), Vec::new(), Vec::new());
    let file_name = vector["file_name"].as_str().map(str::to_owned);
    let mut import_id: Option<String> = None;
    let mut lines = Vec::new();
    for step in steps {
        let at: Moment = typed(&step["at"]);
        let release = step["release"].as_str().map(str::to_owned);
        let (index, names, products) = match release {
            Some(_) => (&index, names.clone(), products.clone()),
            None => (&none, Vec::new(), Vec::new()),
        };
        let id = || import_id.clone().unwrap_or_default();
        let imported = |once: Imported, again: Imported| {
            (written("imported", &once), written("imported", &again))
        };
        let both = [&once_path, &index_path];
        let (line, again) = match text(step, "function").as_str() {
            "preview_import" => imported(
                riffle_core::preview_import(
                    once_path.clone(),
                    game.clone(),
                    text(vector, "text"),
                    currency(vector),
                    names,
                    products,
                    release,
                ),
                index.preview_import(index_path.clone(), text(vector, "text"), currency(vector)),
            ),
            "count_copies" => {
                let [once, again] = both.map(|path| {
                    let counted = riffle_core::count_copies(
                        path.clone(),
                        text(step, "lot_id"),
                        typed(&step["quantity"]),
                        typed(&step["paid"]),
                        typed(&step["day"]),
                        at.clone(),
                    );
                    written("booked", &counted)
                });
                (once, again)
            }
            "move_copies" => {
                let [once, again] = both.map(|path| {
                    let moved = riffle_core::move_copies(
                        path.clone(),
                        text(step, "lot_id"),
                        number(step, "copies"),
                        typed(&step["holding"]),
                        at.clone(),
                    );
                    written("booked", &moved)
                });
                (once, again)
            }
            "collection_gains" => {
                let [once, again] =
                    both.map(|path| written("gains", &riffle_core::collection_gains(path.clone())));
                (once, again)
            }
            "import_collection" => imported(
                riffle_core::import_collection(
                    once_path.clone(),
                    game.clone(),
                    text(vector, "text"),
                    file_name.clone(),
                    currency(vector),
                    names,
                    products,
                    release,
                    at.clone(),
                ),
                index.import_collection(
                    index_path.clone(),
                    text(vector, "text"),
                    file_name.clone(),
                    currency(vector),
                    at,
                ),
            ),
            "rerun_import" => {
                let left_out: Vec<String> = step.get("left_out").map(typed).unwrap_or_default();
                let kept = |item_id: &String| !left_out.contains(item_id);
                let names = names
                    .into_iter()
                    .filter(|name| kept(&name.item_id))
                    .collect();
                let products = (products.into_iter()).filter(|product| kept(&product.item_id));
                imported(
                    riffle_core::rerun_import(
                        once_path.clone(),
                        id(),
                        names,
                        products.collect(),
                        release,
                        at.clone(),
                    ),
                    index.rerun_import(index_path.clone(), id(), left_out, at),
                )
            }
            "settle_import_row" => {
                let row = u32::try_from(step["row"].as_u64().unwrap()).unwrap();
                let product_id = step["product_id"].as_str().map(str::to_owned);
                imported(
                    riffle_core::settle_import_row(
                        once_path.clone(),
                        id(),
                        row,
                        text(step, "item_id"),
                        product_id.clone(),
                        products,
                        at.clone(),
                    ),
                    index.settle_import_row(
                        index_path.clone(),
                        id(),
                        row,
                        text(step, "item_id"),
                        product_id,
                        at,
                    ),
                )
            }
            "undo_import" => imported(
                riffle_core::undo_import(once_path.clone(), id(), at.clone()),
                riffle_core::undo_import(index_path.clone(), id(), at),
            ),
            function => panic!("no function {function}"),
        };
        let made: Value = serde_json::from_str(&line).unwrap();
        import_id = import_id.or_else(|| made["import_id"].as_str().map(str::to_owned));
        assert_eq!(line, again, "{}", vector["name"]);
        lines.push(line);
    }
    for entity in ["imports", "import_rows", "ledger_transactions", "holdings"] {
        let [once, again] = paths
            .clone()
            .map(|path| written("rows", &riffle_core::sync_rows(path, entity.to_owned())));
        assert_eq!(once, again, "{}: {entity}", vector["name"]);
        lines.push(once);
    }
    for path in paths {
        riffle_core::sync_sign_out(path);
    }
    together(&lines)
}

/// The one change waiting to be sent, after checking it carries the row as it stands.
fn the_one_change(database: String, keyring: Keyring, space: &str, fields: &Value) -> String {
    let outgoing = riffle_core::sync_outgoing(database, keyring.clone(), "contract".to_owned(), 10);
    written("outgoing", &outgoing);
    let [change] = outgoing.changes.as_slice() else {
        panic!("one change was expected: {outgoing:?}");
    };
    assert_eq!(change.protocol_version, riffle_core::sync_protocol());
    let version = change.base_version.unwrap_or_default() + 1;
    let sent = riffle_core::decrypt_row(
        keyring.keys,
        change.key_id.clone().unwrap(),
        space.to_owned(),
        change.row_id.clone(),
        version,
        change.payload.clone().unwrap(),
    );
    let sent: Value = serde_json::from_str(&sent.opened.unwrap()).unwrap();
    assert_eq!(&sent, fields);
    change.change_id.clone()
}

/// The service's answer to one change: accepted at a number and a version, or refused.
fn answer(
    change_id: String,
    kind: AnswerKind,
    at: Option<(u64, u32)>,
    code: Option<String>,
) -> Answer {
    Answer {
        change_id,
        kind,
        number: at.map(|(number, _)| number),
        version: at.map(|(_, version)| version),
        key_id: None,
        payload: None,
        code,
    }
}

#[test]
fn a_round_of_sync_goes_as_the_contract_says() {
    let round = read_json("sync/round.json");
    let path = database("round-rust.db");
    let database = || path.clone();
    let keyring = || typed::<Keyring>(&round["keyring"]);
    let space = text(&round, "space_id");
    let (mine, theirs, edit) = (&round["mine"], &round["theirs"], &round["edit"]);
    let mut lines = Vec::new();

    lines.push(written(
        "progress",
        &riffle_core::sync_begin(database(), space.clone()),
    ));

    // The person makes a row, the device sends it sealed for its place, and the service
    // accepts it.
    lines.push(written(
        "applied",
        &riffle_core::sync_apply(database(), operation(mine)),
    ));
    let sent = the_one_change(database(), keyring(), &space, &mine["fields"]);
    let accepted = answer(sent, AnswerKind::Accepted, Some((1, 1)), None);
    let settled = riffle_core::sync_settle(database(), keyring(), vec![accepted]);
    lines.push(written("progress", &settled));

    // A row another device made arrives.
    let key = keyring().keys.remove(0);
    let sealed = riffle_core::encrypt_row(
        key.clone(),
        space.clone(),
        text(theirs, "row_id"),
        1,
        theirs["record"].to_string(),
    );
    let pulled = Pulled {
        kind: PullKind::Changes,
        number: 2,
        changes: vec![AcceptedChange {
            number: 2,
            entity: text(theirs, "entity"),
            row_id: text(theirs, "row_id"),
            version: 1,
            operation: text(theirs, "operation"),
            key_id: Some(key.key_id),
            payload: sealed.sealed,
            protocol_version: riffle_core::sync_protocol(),
        }],
    };
    let checkpoint = riffle_core::sync_checkpoint(database(), keyring(), pulled);
    lines.push(written("progress", &checkpoint));

    // The person edits their row, and the service refuses the edit: the row is as it was,
    // and a notice waits until the person has seen it.
    lines.push(written(
        "applied",
        &riffle_core::sync_apply(database(), operation(edit)),
    ));
    let mut edited = mine["fields"].clone();
    edited["color"] = edit["fields"]["color"].clone();
    let sent = the_one_change(database(), keyring(), &space, &edited);
    let refused = answer(sent, AnswerKind::Refused, None, Some(text(edit, "refused")));
    let settled = riffle_core::sync_settle(database(), keyring(), vec![refused]);
    lines.push(written("progress", &settled));
    let notices = riffle_core::sync_notices(database());
    lines.push(written("rows", &notices));
    let [notice] = notices.notices.as_slice() else {
        panic!("one notice was expected: {notices:?}");
    };
    lines.push(written(
        "progress",
        &riffle_core::sync_dismiss(database(), notice.id),
    ));

    // Both rows are held, and the device's digests agree with themselves.
    let rows = riffle_core::sync_rows(database(), text(mine, "entity"));
    lines.push(written("rows", &rows));
    let digests = riffle_core::sync_digests(database());
    lines.push(written("verification", &digests));
    let verified = riffle_core::sync_verify(database(), digests.entities);
    lines.push(written("verification", &verified));

    // A new key for the space: both rows are queued to be sealed again under it.
    let mut rotated = keyring();
    let new: SpaceKey = typed(&round["rotated"]);
    rotated.current = new.key_id.clone();
    rotated.keys.push(new);
    lines.push(written(
        "resealed",
        &riffle_core::sync_reseal(database(), rotated),
    ));

    // Signing out leaves nothing behind.
    lines.push(written("progress", &riffle_core::sync_sign_out(database())));
    assert!(!Path::new(&database()).exists());
    run_document("sync/round.json", &lines);
}
