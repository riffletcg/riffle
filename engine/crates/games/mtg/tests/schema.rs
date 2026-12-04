//! The behaviour language's schema is written from the language's types, and it and the
//! reader accept the same documents.

use std::path::PathBuf;

use riffle_engine::language::{Document, VERSION, read};
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn schema_path() -> PathBuf {
    root().join("contracts/behaviours/behaviour.schema.json")
}

/// The schema as the language's types give it, with the one version it describes.
fn written() -> String {
    let mut schema = serde_json::to_value(schemars::schema_for!(Document)).unwrap();
    schema["$id"] = json!("https://riffletcg.com/contracts/behaviours/behaviour.schema.json");
    schema["title"] = json!("Behaviour document");
    schema["properties"]["language_version"] = json!({"const": VERSION});
    serde_json::to_string_pretty(&schema).unwrap() + "\n"
}

/// Run with `RIFFLE_WRITE_SCHEMA=1` to write the file after the language has changed.
#[test]
fn the_schema_file_is_the_one_the_languages_types_give() {
    if std::env::var_os("RIFFLE_WRITE_SCHEMA").is_some() {
        std::fs::write(schema_path(), written()).unwrap();
    }
    let kept = std::fs::read_to_string(schema_path()).unwrap();
    assert!(
        kept == written(),
        "engine/contracts/behaviours/behaviour.schema.json is not what the language's types \
         give; run this test with RIFFLE_WRITE_SCHEMA=1 to write it again"
    );
    println!("✓ The schema file is the one the types of language {VERSION} give.");
}

#[test]
fn every_behaviour_fits_the_schema_and_the_schema_refuses_what_the_reader_refuses() {
    let schema = std::fs::read_to_string(schema_path()).unwrap();
    let schema = jsonschema::validator_for(&serde_json::from_str(&schema).unwrap())
        .expect("the schema is a schema");
    let mut documents = Vec::new();
    for entry in std::fs::read_dir(root().join("behaviours/mtg")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|kind| kind == "json") && !path.ends_with("manifest.json") {
            let document: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let wrong: Vec<String> = schema
                .iter_errors(&document)
                .map(|error| format!("{} at {}", error, error.instance_path()))
                .collect();
            assert!(
                wrong.is_empty(),
                "{} does not fit the schema: {wrong:?}",
                path.display()
            );
            assert!(
                read(&document.to_string()).is_ok(),
                "{} is not read",
                path.display()
            );
            documents.push(document);
        }
    }
    assert!(documents.len() >= 30, "the release's documents were found");

    let named = |name: &str| {
        documents
            .iter()
            .find(|document| document["behaviour"]["name"] == name)
            .unwrap()
            .clone()
    };
    type Spoil<'a> = &'a dyn Fn(&mut Value);
    let spoilt: [(&str, &str, Spoil); 12] = [
        ("another language version", "Lightning Bolt", &|d| {
            d["language_version"] = json!("9.0.0")
        }),
        ("a status there is not", "Lightning Bolt", &|d| {
            d["status"] = json!("proven")
        }),
        ("a source there is not", "Lightning Bolt", &|d| {
            d["source"] = json!("guessed")
        }),
        ("no types", "Lightning Bolt", &|d| {
            drop(d["behaviour"].as_object_mut().unwrap().remove("types"))
        }),
        ("a field there is not", "Lightning Bolt", &|d| {
            d["behaviour"]["rules_text"] = json!("3 damage")
        }),
        ("a mana symbol there is not", "Lightning Bolt", &|d| {
            d["behaviour"]["cost"] = json!("{Q}")
        }),
        ("mana without braces", "Grizzly Bears", &|d| {
            d["behaviour"]["cost"] = json!("1G")
        }),
        ("a kind of ability there is not", "Lightning Bolt", &|d| {
            d["behaviour"]["abilities"][0]["kind"] = json!("modal")
        }),
        ("an effect there is not", "Lightning Bolt", &|d| {
            d["behaviour"]["abilities"][0]["effects"][0] = json!({"teleport": {"count": 1}})
        }),
        ("a field an effect does not have", "Lightning Bolt", &|d| {
            d["behaviour"]["abilities"][0]["effects"][0]["damage"]["divided"] = json!(true)
        }),
        ("a zone there is not", "Furnace of Rath", &|d| {
            d["behaviour"]["abilities"][0]["zone"] = json!("attic")
        }),
        ("an ability with nothing in it", "Furnace of Rath", &|d| {
            d["behaviour"]["abilities"][0] = json!({"kind": "static"})
        }),
    ];
    for (what, name, spoil) in spoilt {
        let mut bad = named(name);
        spoil(&mut bad);
        assert!(
            schema.iter_errors(&bad).next().is_some(),
            "the schema accepts {what}"
        );
        assert!(read(&bad.to_string()).is_err(), "the reader accepts {what}");
    }
    println!(
        "✓ {} behaviours fit the schema, and 12 spoilt documents are refused by the schema and by the reader.",
        documents.len()
    );
}
