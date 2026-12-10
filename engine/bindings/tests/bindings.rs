//! The browser's six functions, called as plain Rust. The WebAssembly build is held to the
//! same answers by `wasm/tests/playtest.test.mjs`, which reads the same cases and checks
//! the same digests.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use riffle_engine_bindings::{coverage, record, reset, run, step, version};
use riffle_engine_runner::definition::SCHEMA_VERSION;
use riffle_engine_runner::record::sha256;
use serde_json::{Map, Value, json};

fn engine() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// A file's text, by its path from `engine/`.
fn text(path: &str) -> String {
    let path = engine().join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn parsed(answer: &str) -> Value {
    serde_json::from_str(answer).unwrap_or_else(|error| panic!("{error}: {answer:.300}"))
}

/// A game's behaviours as the repository keeps them, as `run` takes them: the manifest's
/// text and each document's, by its file's name.
fn behaviours(game: &str) -> Value {
    let folder = format!("behaviours/{game}");
    let mut documents = BTreeMap::new();
    for entry in fs::read_dir(engine().join(&folder)).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".json") && name != "manifest.json" {
            documents.insert(name.clone(), text(&format!("{folder}/{name}")));
        }
    }
    json!({"manifest": text(&format!("{folder}/manifest.json")), "documents": documents})
}

/// A game's stand-in catalog, named as a catalog release names itself: by its name,
/// version, and digest, beside the names a list is matched against.
fn catalog(game: &str) -> Value {
    let file = text(&format!("contracts/fixtures/{game}.json"));
    let mut read = parsed(&file);
    let mut named = json!({"dataset": "catalog", "version": "fixture.2",
        "manifest_sha256": sha256(file.as_bytes()), "names": read["names"].take()});
    if let Some(products) = read.get_mut("products") {
        named["products"] = products.take();
    }
    named
}

/// An example experiment's definition.
fn example(name: &str) -> Value {
    parsed(&text(&format!("contracts/examples/{name}")))
}

/// What an example experiment reads, as `run` takes it: each file it names, as text.
fn inputs(name: &str) -> Value {
    let definition = example(name);
    let file = |path: &Value| text(&format!("contracts/examples/{}", path.as_str().unwrap()));
    let mut inputs = json!({
        "list": file(&definition["list"]),
        "catalog": file(&definition["releases"]["catalog"]["path"]),
    });
    if definition["releases"].get("behaviours").is_some() {
        inputs["behaviours"] = behaviours(definition["game"].as_str().unwrap());
    }
    if let Some(opponent) = definition["run"].get("opponent") {
        inputs["opponent"] = json!(file(opponent));
    }
    if let Some(recipe) = definition["run"].get("recipe") {
        inputs["format"] = json!(file(recipe));
    }
    inputs
}

/// Put a value at a JSON pointer, or take out what is there when the value is null.
fn put(value: &mut Value, pointer: &str, given: Value) {
    let (parent, last) = pointer.rsplit_once('/').unwrap();
    let parent = value
        .pointer_mut(parent)
        .unwrap_or_else(|| panic!("no {pointer}"));
    match (parent, given) {
        (Value::Object(fields), Value::Null) => drop(fields.remove(last)),
        (Value::Object(fields), given) => drop(fields.insert(last.to_owned(), given)),
        (Value::Array(values), Value::Null) => drop(values.remove(last.parse().unwrap())),
        (Value::Array(values), given) => {
            // The place just past the end adds the value.
            let at: usize = last.parse().unwrap();
            drop(values.splice(at..(at + 1).min(values.len()), [given]));
        }
        (other, _) => panic!("{pointer}: {other} holds nothing"),
    }
}

/// What a source object of cases.json gives, or none if the object is not one.
fn source(fields: &Map<String, Value>) -> Option<Value> {
    let (name, given) = fields.iter().find(|(name, _)| name.as_str() != "set")?;
    if fields.len() > 1 + usize::from(fields.contains_key("set")) {
        return None;
    }
    let named = given.as_str().unwrap_or_default();
    let mut made = match name.as_str() {
        "file" => json!(text(named)),
        "document" => parsed(&text(named)),
        "json" => json!(resolve(given).to_string()),
        "behaviours" => behaviours(named),
        "catalog" => catalog(named),
        "example" => example(named),
        "inputs" => inputs(named),
        "published" => published(named),
        "reset" => {
            let seed = given[0].as_f64().unwrap();
            let mut dealt = parsed(&reset(seed, &resolve(&given[1]).to_string()));
            assert_eq!(dealt["problems"], json!([]), "{dealt:.300}");
            dealt["state"].take()
        }
        _ => return None,
    };
    let set = fields
        .get("set")
        .and_then(Value::as_object)
        .into_iter()
        .flatten();
    for (pointer, value) in set {
        put(&mut made, pointer, resolve(value));
    }
    Some(made)
}

/// An argument of a case, made from what cases.json writes.
fn resolve(given: &Value) -> Value {
    match given {
        Value::Array(values) => values.iter().map(resolve).collect(),
        Value::Object(fields) => source(fields).unwrap_or_else(|| {
            let fields = fields
                .iter()
                .map(|(name, value)| (name.clone(), resolve(value)));
            Value::Object(fields.collect())
        }),
        value => value.clone(),
    }
}

/// Call a function of the interface with the arguments of a case.
fn call(name: &str, args: &[Value]) -> String {
    let text = |at: usize| args[at].as_str().unwrap().to_owned();
    let number = |at: usize| args[at].as_f64().unwrap();
    match name {
        "coverage" => coverage(&text(0), &text(1), &text(2)),
        "run" => run(&text(0), &text(1)),
        "reset" => reset(number(0), &text(1)),
        "step" => step(&text(0), u32::try_from(args[1].as_u64().unwrap()).unwrap()),
        "record" => record(&text(0), &text(1)),
        _ => panic!("there is no function {name}"),
    }
}

/// The codes the engine answers with, each with the shapes of its values.
fn listed() -> BTreeMap<String, Value> {
    let read = parsed(&text("contracts/problems.json"));
    serde_json::from_value(read["problems"].clone()).unwrap()
}

/// Every problem an answer holds, those given as another's reason or findings among them.
fn problems(answer: &Value, found: &mut Vec<Value>) {
    let held = [
        &answer["problems"],
        &answer["refusals"],
        &answer["params"]["problems"],
    ];
    let reason = Some(&answer["params"]["reason"]).filter(|reason| reason.get("code").is_some());
    for problem in held
        .into_iter()
        .flat_map(|list| list.as_array())
        .flatten()
        .chain(reason)
    {
        found.push(problem.clone());
        problems(problem, found);
    }
}

/// Each problem of an answer whose values are not those problems.json lists for its code.
fn unlisted(answer: &Value, listed: &BTreeMap<String, Value>) -> Vec<String> {
    let mut found = Vec::new();
    problems(answer, &mut found);
    let mut wrong = Vec::new();
    for problem in found {
        let code = problem["code"].as_str().unwrap();
        let shapes = listed.get(code).map(|about| about["params"].clone());
        let shapes: Vec<BTreeSet<String>> =
            serde_json::from_value(shapes.unwrap_or_default()).unwrap_or_default();
        let params = problem["params"].as_object().into_iter().flatten();
        let names: BTreeSet<String> = params.map(|(name, _)| name.clone()).collect();
        if !shapes.contains(&names) {
            wrong.push(format!("{code} has the values {names:?}"));
        }
    }
    wrong
}

/// A file's cases, each with the SHA-256 of its answer, and every way an answer differs
/// from what its case expects.
struct Checked {
    digests: Vec<(String, String)>,
    wrong: Vec<String>,
}

/// Run each case of a file and check its answer.
fn checked(file: &str, cases: &str) -> Checked {
    let listed = listed();
    let read = parsed(&text(file));
    let mut checked = Checked {
        digests: Vec::new(),
        wrong: Vec::new(),
    };
    for case in read[cases].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let args: Vec<Value> = case["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(resolve)
            .collect();
        let answer = call(case["call"].as_str().unwrap(), &args);
        let read = parsed(&answer);
        for (pointer, expected) in case["expect"].as_object().unwrap() {
            if read.pointer(pointer) != Some(expected) {
                let got = read.pointer(pointer);
                (checked.wrong).push(format!(
                    "{name} {pointer}: expected {expected}, got {got:?} in {answer:.400}"
                ));
            }
        }
        let unlisted = unlisted(&read, &listed).into_iter();
        checked
            .wrong
            .extend(unlisted.map(|wrong| format!("{name} {wrong}")));
        // A record names the platform it was made on, so only the part a call names is
        // held to its digest.
        let part = case.get("sha256_of").and_then(Value::as_str);
        let part = part.and_then(|pointer| read.pointer(pointer)?.as_str());
        let digest = sha256(part.unwrap_or(&answer).as_bytes());
        checked.digests.push((name.to_owned(), digest));
    }
    checked
}

#[test]
fn every_refusal_gives_its_code_and_values() {
    let checked = checked("bindings/tests/cases.json", "cases");
    assert!(checked.wrong.is_empty(), "{:#?}", checked.wrong);
    println!(
        "Each of {} cases was refused or answered as cases.json says, with the values problems.json lists.",
        checked.digests.len()
    );
}

#[test]
fn the_golden_calls_give_the_answers_the_webassembly_build_must_give() {
    let golden = parsed(&text("bindings/tests/golden.json"));
    let checked = checked("bindings/tests/golden.json", "calls");
    assert!(checked.wrong.is_empty(), "{:#?}", checked.wrong);
    let kept = golden["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| &call["sha256"]);
    let changed: Vec<_> = (checked.digests.iter().zip(kept))
        .filter(|((_, digest), kept)| *kept != digest)
        .collect();
    assert!(changed.is_empty(), "these answers changed: {changed:#?}");
    println!(
        "The {} golden calls gave their golden answers.",
        checked.digests.len()
    );
}

#[test]
fn version_names_every_version_and_each_games_policies() {
    let read = parsed(&version());
    assert_eq!(read["problems"], json!([]));
    assert_eq!(read["experiment"], SCHEMA_VERSION);
    assert_eq!(read["games"], json!(["mtg", "fab"]));
    let names = |policies: &Value| -> Vec<String> {
        let policies = policies.as_array().unwrap().iter();
        policies
            .map(|policy| policy["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(&read["policies"]),
        ["random", "search", "ismcts", "curve", "strike"]
    );
    assert_eq!(
        names(&read["seats"]["fab"]),
        ["random", "search", "ismcts", "strike"]
    );
    let (magic, fab) = (&read["played"]["mtg"], &read["played"]["fab"]);
    assert_eq!(magic["outcomes"], json!(["damage", "cast", "lands"]));
    assert_eq!(
        (&magic["hand"], &magic["mulligan"]),
        (&json!(7), &json!(true))
    );
    assert_eq!(
        magic["sections"][0],
        json!({"name": "commander", "role": "commander", "most": 2})
    );
    assert_eq!(
        (&fab["hand"], &fab["mulligan"]),
        (&json!("intellect"), &json!(false))
    );
    assert_eq!(fab["sections"][0], json!({"name": "hero", "role": "hero"}));
    assert_eq!(fab["zones"]["library"], "deck");
    println!(
        "version answered in the envelope, with the definition's version, each game's \
         policies, and what each game plays."
    );
}

/// Magic's behaviours as the platform publishes them: the release manifest, naming the
/// catalog release they were built from by its digest, and each document at
/// `behaviours/<item>.json`.
fn published(catalog: &str) -> Value {
    let repository = behaviours("mtg");
    let documents: BTreeMap<String, &Value> = (repository["documents"].as_object().unwrap())
        .iter()
        .map(|(name, text)| (format!("behaviours/{name}"), text))
        .collect();
    let release = json!({
        "manifest_version": "2.0.0",
        "dataset": "behaviours",
        "version": "0.20261202.0",
        "build_id": "20261202T130000Z-c0ffeec",
        "created": "2026-12-02T13:00:00Z",
        "built_from": [{"dataset": "catalog", "version": "fixture.2", "manifest_sha256": catalog}],
        "coverage": {"feeds": [], "excluded": [], "behaviours": {"mtg": {"items_tested": 1.0}}},
    });
    json!({"release": release.to_string(), "documents": documents})
}

/// Play a game to its end one decision at a time, choosing each option as told.
fn played(setup: &Value, choose: impl Fn(&Value) -> u32) -> Value {
    let mut observed = parsed(&reset(9.0, &resolve(setup).to_string()));
    assert_eq!(observed["problems"], json!([]), "{observed:.300}");
    while observed["over"] == false {
        observed = parsed(&step(&observed["state"].to_string(), choose(&observed)));
        assert_eq!(observed["problems"], json!([]), "{observed:.300}");
    }
    observed
}

#[test]
fn games_of_both_games_are_played_one_decision_at_a_time_and_recorded() {
    let magic = json!({
        "seats": [{"deck": [{"item_id": "mountain", "count": 20}, {"item_id": "lightning-bolt", "count": 20}],
                   "plays": {"policy": "person"}}],
        "behaviours": [{"document": "behaviours/mtg/mountain.json"}, {"document": "behaviours/mtg/lightning-bolt.json"}],
        "turns": 4,
        "goldfish": true,
    });
    let observed = played(&magic, |observed| {
        let last = observed["asking"]["options"].as_array().unwrap().len() - 1;
        if observed["asking"]["asked"] == "mulligan" {
            0
        } else {
            riffle_engine::saturate(last)
        }
    });
    assert!(observed["log"].as_array().unwrap().len() > 4);

    let deck = json!([
        {"item_id": "brisk-recruit", "count": 1},
        {"item_id": "training-blade", "count": 1},
        {"item_id": "ember-strike-red", "count": 20},
        {"item_id": "ember-strike-blue", "count": 20}
    ]);
    let documents: Vec<Value> = [
        "brisk-recruit",
        "training-blade",
        "ember-strike-red",
        "ember-strike-blue",
    ]
    .iter()
    .map(|item| json!({"document": format!("behaviours/fab/{item}.json")}))
    .collect();
    let fab = json!({
        "game": "fab",
        "seats": [{"deck": deck, "plays": {"policy": "person"}}, {"deck": deck, "plays": {"policy": "strike"}}],
        "behaviours": documents,
        "turns": 6,
    });
    let observed = played(&fab, |_| 0);
    assert_eq!(observed["state"]["game"], "fab");
    let context = json!({
        "name": "A game of Flesh and Blood", "description": "Played to its end.",
        "releases": {
            "catalog": {"dataset": "catalog", "version": "fixture.2", "manifest_sha256": "a".repeat(64)},
            "behaviours": {"dataset": "behaviours", "version": "fixture.2", "manifest_sha256": "b".repeat(64)}
        },
        "started": 1, "ended": 2,
    });
    let recorded = parsed(&record(
        &observed["state"].to_string(),
        &context.to_string(),
    ));
    assert_eq!(recorded["problems"], json!([]), "{recorded:.300}");
    let game = parsed(recorded["files"]["game.json"].as_str().unwrap());
    assert_eq!(
        (&game["game"], &game["over"]),
        (&json!("fab"), &json!(true))
    );
    assert_eq!(game["seats"][1]["policy"], json!(["strike", "1"]));
    println!(
        "A goldfish game of Magic and a game of Flesh and Blood were played to their ends one \
         decision at a time, and the second was recorded."
    );
}

/// The code literals of a source file's text before its tests.
fn codes(source: &str, found: &mut BTreeSet<String>) {
    let source = source.split("#[cfg(test)]").next().unwrap_or_default();
    for piece in source.split('"').skip(1).step_by(2) {
        let shaped = piece.split_once('.').is_some_and(|(family, name)| {
            ["engine", "run", "definition", "draft", "fab"].contains(&family)
                && !name.is_empty()
                && name
                    .chars()
                    .all(|letter| letter.is_ascii_lowercase() || letter == '_')
        });
        if shaped {
            found.insert(piece.to_owned());
        }
    }
}

/// Every file under a folder with an extension given, by its path, as text.
fn files(folder: &Path, extensions: &[&str], read: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let extension = path.extension().and_then(|extension| extension.to_str());
        if path.is_dir() {
            files(&path, extensions, read);
        } else if extension.is_some_and(|extension| extensions.contains(&extension)) {
            let text = fs::read_to_string(&path).unwrap();
            read.push((path, text));
        }
    }
}

#[test]
fn every_code_is_listed_with_its_values_and_reached() {
    let listed = listed();
    let mut sources = Vec::new();
    for folder in [
        "crates/engine/src",
        "crates/runner/src",
        "crates/games",
        "bindings/src",
    ] {
        files(&engine().join(folder), &["rs"], &mut sources);
    }
    let mut raised = BTreeSet::new();
    for (_, source) in &sources {
        codes(source, &mut raised);
    }
    let known: BTreeSet<String> = listed.keys().cloned().collect();
    assert_eq!(raised, known, "the codes raised are the codes listed");

    let mut tests = Vec::new();
    for folder in [
        "crates",
        "bindings/src",
        "bindings/tests",
        "bindings/wasm/tests",
    ] {
        files(&engine().join(folder), &["rs", "json", "mjs"], &mut tests);
    }
    // A source file's tests follow its code; a file in a tests folder is all tests.
    let tests: Vec<&str> = (tests.iter())
        .filter_map(|(path, text)| match text.split_once("#[cfg(test)]") {
            _ if path.components().any(|part| part.as_os_str() == "tests") => Some(text.as_str()),
            Some((_, tests)) => Some(tests),
            None => None,
        })
        .collect();
    let unreached: Vec<&String> = (listed.iter())
        .filter(|(code, about)| {
            let reached = tests
                .iter()
                .any(|text| text.contains(&format!("\"{code}\"")));
            about.get("unreached").is_none() && !reached
        })
        .map(|(code, _)| code)
        .collect();
    assert!(unreached.is_empty(), "no test reaches {unreached:?}");
    println!(
        "Each of the {} codes the engine raises is listed in problems.json, and reached by a test or said to be unreachable.",
        known.len()
    );
}
