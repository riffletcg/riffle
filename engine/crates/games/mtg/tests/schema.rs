//! The behaviour language's schema and its reader accept the same documents. The runner's
//! schema test keeps the schema the one the language's types give.

use std::path::PathBuf;

use riffle_engine::language::read;
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn schema_path() -> PathBuf {
    root().join("contracts/behaviours/behaviour.schema.json")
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
        ("a symbol that names no kind", "Grizzly Bears", &|d| {
            d["behaviour"]["cost"] = json!("{1}{2/P}")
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
        ("a zone not written as a name", "Furnace of Rath", &|d| {
            d["behaviour"]["abilities"][0]["zone"] = json!("The Attic")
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
    // What the core's notation writes besides braces reads, and fits, as the braces do.
    for cost in ["1g", "{W/U/P}", "{3/G}", " {1} r "] {
        let mut written = named("Grizzly Bears");
        written["behaviour"]["cost"] = json!(cost);
        let wrong: Vec<String> = schema
            .iter_errors(&written)
            .map(|error| error.to_string())
            .collect();
        assert!(wrong.is_empty(), "the schema refuses {cost}: {wrong:?}");
        assert!(
            read(&written.to_string()).is_ok(),
            "the reader refuses {cost}"
        );
    }
    // A zone is any name, and a game refuses one it does not have.
    let mut elsewhere = named("Furnace of Rath");
    elsewhere["behaviour"]["abilities"][0]["zone"] = json!("attic");
    assert!(schema.iter_errors(&elsewhere).next().is_none());
    let document = read(&elsewhere.to_string()).expect("a zone a game may declare reads");
    let attic = riffle_engine::Zone::new("attic").unwrap();
    assert_eq!(
        riffle_engine_mtg::RULES.lacks(&document.behaviour),
        Some(attic)
    );
    println!(
        "✓ {} behaviours fit the schema, 12 spoilt documents are refused by the schema and by the reader, \
         the core's other ways of writing a cost are accepted by both, and Magic refuses a zone it does not have.",
        documents.len()
    );
}
