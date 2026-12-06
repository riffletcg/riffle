//! The browser's five functions, called as plain Rust. The WebAssembly build is held to the
//! same answers by `wasm/tests/playtest.test.mjs`, which checks the same digests.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use riffle_engine_bindings::{coverage, reset, run, step, version};
use riffle_engine_runner::record::sha256;
use serde_json::{Value, json};

fn engine() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The behaviours release as the page sends it: the manifest's text and each document's.
fn behaviours() -> Value {
    let folder = engine().join("behaviours/mtg");
    let mut documents = BTreeMap::new();
    for entry in fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if path.is_file() && name.ends_with(".json") && name != "manifest.json" {
            documents.insert(name, text(&path));
        }
    }
    json!({"manifest": text(&folder.join("manifest.json")), "documents": documents})
}

/// An example experiment's definition, with a number of games of its own, and its inputs,
/// as the page sends them.
fn example(name: &str, games: u64) -> (String, String) {
    let examples = engine().join("contracts/examples");
    let mut read: Value = serde_json::from_str(&text(&examples.join(name))).unwrap();
    read["games"] = json!(games);
    let inputs = json!({
        "list": text(&examples.join(read["list"].as_str().unwrap())),
        "catalog": text(&examples.join(read["releases"]["catalog"]["path"].as_str().unwrap())),
        "behaviours": behaviours(),
    });
    (read.to_string(), inputs.to_string())
}

fn golden() -> Value {
    serde_json::from_str(&text(&engine().join("bindings/tests/golden.json"))).unwrap()
}

fn parsed(answer: &str) -> Value {
    serde_json::from_str(answer).unwrap()
}

#[test]
fn the_golden_experiments_give_the_answers_the_webassembly_build_must_give() {
    // Fewer games than the examples play, so that a debug build checks them quickly.
    for (name, kind, games) in [
        ("goldfish.json", "goldfish", 2000),
        ("draws.json", "draws", 100_000),
    ] {
        let (definition, inputs) = example(name, games);
        let answer = run(&definition, &inputs);
        let read = parsed(&answer);
        assert_eq!(read["problems"], json!([]), "{answer:.300}");
        assert_eq!(read["experiment"]["exact_checks"]["passed"], true, "{kind}");
        assert_eq!(
            sha256(answer.as_bytes()),
            golden()[kind],
            "the {kind} answer changed"
        );
    }
    println!(
        "The goldfish and draws examples gave their golden answers, and passed the exact check."
    );
}

/// A behaviours release as the platform publishes it: its release manifest, naming the
/// catalog release it was built from, and each document at `behaviours/<item>.json`.
fn published(catalog: &str) -> Value {
    let repository = behaviours();
    let documents: BTreeMap<String, &Value> = repository["documents"]
        .as_object()
        .unwrap()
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

#[test]
fn a_run_reads_a_published_release_for_a_catalog_release_named_as_coverage_names_it() {
    let digest = "c".repeat(64);
    let (definition, inputs) = example("goldfish.json", 200);
    let mut inputs: Value = parsed(&inputs);
    let mut catalog: Value = parsed(inputs["catalog"].as_str().unwrap());
    catalog["dataset"] = json!("catalog");
    catalog["version"] = json!("fixture.2");
    catalog["manifest_sha256"] = json!(digest);
    inputs["catalog"] = json!(catalog.to_string());
    inputs["behaviours"] = published(&digest);
    let read = parsed(&run(&definition, &inputs.to_string()));
    assert_eq!(read["problems"], json!([]), "{read:.300}");
    let releases = &read["experiment"]["releases"];
    assert_eq!(releases["catalog"]["manifest_sha256"], json!(digest));
    assert_eq!(releases["behaviours"]["version"], "0.20261202.0");
    assert_eq!(
        releases["behaviours"]["build_id"],
        "20261202T130000Z-c0ffeec"
    );

    catalog["version"] = json!("fixture.3");
    inputs["catalog"] = json!(catalog.to_string());
    let refused = parsed(&run(&definition, &inputs.to_string()));
    let problem = &refused["problems"][0];
    assert_eq!(problem["code"], "engine.run_refused");
    assert_eq!(problem["params"]["reason"]["code"], "run.catalog_mismatch");

    let mut none: Value = parsed(&definition);
    none["games"] = json!(0);
    let invalid = parsed(&run(&none.to_string(), &inputs.to_string()));
    let reason = &invalid["problems"][0]["params"]["reason"];
    assert_eq!(invalid["problems"][0]["code"], "engine.definition_invalid");
    assert_eq!(
        (&reason["code"], &reason["params"]["games"]),
        (&json!("definition.games_invalid"), &json!(0))
    );
    println!(
        "A published behaviours release ran for the catalog release it names, another catalog \
         release was refused, and each refusal gave its reason as a code with its values."
    );
}

/// The stand-in catalog as a page names a catalog release: by its name, version, and
/// digest, with the names a list is matched against.
fn catalog() -> Value {
    let file = text(&engine().join("contracts/fixtures/mtg.json"));
    let read: Value = serde_json::from_str(&file).unwrap();
    json!({"dataset": "catalog", "version": "fixture.2", "manifest_sha256": sha256(file.as_bytes()),
        "names": read["names"], "products": read["products"]})
}

#[test]
fn coverage_shows_what_the_engine_cannot_play_and_refuses_another_catalog() {
    let manifest = text(&engine().join("behaviours/mtg/manifest.json"));
    let list = "4 Lightning Bolt\n20 Mountain\n2 Storm Crow\n";
    let read = parsed(&coverage(list, &catalog().to_string(), &manifest));
    assert_eq!(read["problems"], json!([]));
    assert_eq!(read["cards"][0]["status"], "tested");
    assert_eq!(
        read["cards"][2]["item_id"],
        Value::Null,
        "Storm Crow is not in the catalog"
    );
    assert_eq!(
        (read["playable"].clone(), read["lowest"].clone()),
        (json!(false), Value::Null)
    );

    let release = published(catalog()["manifest_sha256"].as_str().unwrap()).to_string();
    let read_published = parsed(&coverage(list, &catalog().to_string(), &release));
    assert_eq!(
        read_published["cards"], read["cards"],
        "a published release reads alike"
    );

    let mut other = catalog();
    other["manifest_sha256"] = json!("0".repeat(64));
    let refused = parsed(&coverage(list, &other.to_string(), &manifest));
    assert_eq!(refused["problems"][0]["code"], "engine.release_mismatch");
    let refused = parsed(&coverage(list, &other.to_string(), &release));
    assert_eq!(refused["problems"][0]["code"], "engine.release_mismatch");
}

#[test]
fn a_goldfish_game_is_played_through_reset_and_step() {
    let manifest: Value = parsed(&text(&engine().join("behaviours/mtg/manifest.json")));
    let documents: Vec<Value> = ["mountain", "lightning-bolt"]
        .iter()
        .map(|item| parsed(&text(&engine().join(format!("behaviours/mtg/{item}.json")))))
        .collect();
    assert!(manifest["items"]["mountain"].is_string());
    let setup = json!({
        "seats": [{"deck": [{"item_id": "mountain", "count": 20}, {"item_id": "lightning-bolt", "count": 20}],
                   "plays": {"policy": "person"}}],
        "behaviours": documents,
        "turns": 4,
        "goldfish": true,
    });
    let mut observed = parsed(&reset(9.0, &setup.to_string()));
    assert_eq!(observed["asking"]["asked"], "mulligan");
    let wrong = parsed(&step(&observed["state"].to_string(), 7));
    assert_eq!(wrong["problems"][0]["code"], "engine.action_invalid");
    while observed["over"] == false {
        let last = observed["asking"]["options"].as_array().unwrap().len() - 1;
        let action = if observed["asking"]["asked"] == "mulligan" {
            0
        } else {
            last
        };
        observed = parsed(&step(&observed["state"].to_string(), action as u32));
        assert_eq!(observed["problems"], json!([]), "{observed}");
    }
    let dealt = observed["log"].as_array().unwrap().len();
    assert!(dealt > 4, "the person chose {dealt} times");
    assert_eq!(
        parsed(&reset(-1.0, &setup.to_string()))["problems"][0]["code"],
        "engine.seed_invalid"
    );
    assert_eq!(parsed(&version())["policies"][1]["name"], "search");
}

/// A behaviours release of Flesh and Blood as the page sends it.
fn fab_behaviours() -> Value {
    let folder = engine().join("behaviours/fab");
    let mut documents = BTreeMap::new();
    for entry in fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if path.is_file() && name.ends_with(".json") && name != "manifest.json" {
            documents.insert(name, text(&path));
        }
    }
    json!({"manifest": text(&folder.join("manifest.json")), "documents": documents})
}

#[test]
fn flesh_and_blood_plays_through_coverage_run_reset_and_step() {
    let examples = engine().join("contracts/examples");
    let list = text(&examples.join("lists/recruit.txt"));
    let file = text(&engine().join("contracts/fixtures/fab.json"));
    let read: Value = serde_json::from_str(&file).unwrap();
    let catalog = json!({"dataset": "catalog", "version": "fixture.2",
        "manifest_sha256": sha256(file.as_bytes()), "names": read["names"], "products": []});
    let manifest = text(&engine().join("behaviours/fab/manifest.json"));
    let covered = parsed(&coverage(&list, &catalog.to_string(), &manifest));
    assert_eq!(covered["problems"], json!([]), "{covered}");
    assert_eq!(covered["playable"], true);
    assert_eq!(covered["cards"][0]["item_id"], "brisk-recruit");
    assert_eq!(
        covered["cards"][4]["item_id"], "ember-strike-red",
        "a pitch's colour tells the cards of a name apart"
    );

    let mut definition: Value = parsed(&text(&examples.join("fab-goldfish.json")));
    definition["games"] = json!(100);
    let inputs = json!({"list": list, "catalog": file, "behaviours": fab_behaviours()});
    let ran = parsed(&run(&definition.to_string(), &inputs.to_string()));
    assert_eq!(ran["problems"], json!([]), "{ran:.300}");
    assert_eq!(ran["experiment"]["seats"][0]["game"], "fab");

    let documents: Vec<Value> = [
        "brisk-recruit",
        "training-blade",
        "ember-strike-red",
        "ember-strike-blue",
    ]
    .iter()
    .map(|item| parsed(&text(&engine().join(format!("behaviours/fab/{item}.json")))))
    .collect();
    let deck = json!([
        {"item_id": "brisk-recruit", "count": 1},
        {"item_id": "training-blade", "count": 1},
        {"item_id": "ember-strike-red", "count": 20},
        {"item_id": "ember-strike-blue", "count": 20}
    ]);
    let setup = json!({
        "game": "fab",
        "seats": [{"deck": deck, "plays": {"policy": "person"}}, {"deck": deck, "plays": {"policy": "random"}}],
        "behaviours": documents,
        "turns": 6,
    });
    let mut observed = parsed(&reset(3.0, &setup.to_string()));
    assert_eq!(observed["problems"], json!([]), "{observed}");
    assert_eq!(observed["state"]["game"], "fab");
    while observed["over"] == false {
        observed = parsed(&step(&observed["state"].to_string(), 0));
        assert_eq!(observed["problems"], json!([]), "{observed}");
    }
    let mut unknown = setup.clone();
    unknown["game"] = json!("ygo");
    assert_eq!(
        parsed(&reset(3.0, &unknown.to_string()))["problems"][0]["code"],
        "engine.setup_invalid"
    );
    assert_eq!(parsed(&version())["games"], json!(["mtg", "fab"]));
    println!(
        "A Flesh and Blood list's coverage was read, its goldfish experiment ran, and a game was \
         played to its end one decision at a time."
    );
}
