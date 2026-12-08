//! The definition's schema, which other languages read, refuses what the reader refuses.

use std::fs;
use std::path::PathBuf;

use crate::support::*;

#[test]
fn the_examples_fit_the_schema_and_the_schema_refuses_what_the_reader_refuses() {
    let read = |path: PathBuf| -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).expect("the file is JSON")
    };
    let schema = read(contracts().join("experiment.schema.json"));
    let schema = jsonschema::validator_for(&schema).expect("the schema is a schema");
    type Spoil<'a> = &'a dyn Fn(&mut Value);
    let always: [(&str, Spoil); 6] = [
        ("another version", &|d| d["schema_version"] = json!("9.0.0")),
        ("a seed JSON cannot hold", &|d| {
            d["seed"] = json!(1u64 << 53)
        }),
        ("no games", &|d| d["games"] = json!(0)),
        ("more games than a counter holds", &|d| {
            d["games"] = json!(1u64 << 32)
        }),
        ("a field there is not", &|d| d["threads"] = json!(4)),
        ("no list", &|d| {
            drop(d.as_object_mut().unwrap().remove("list"))
        }),
    ];
    let of_a_game: [(&str, Spoil); 3] = [
        ("no turns", &|d| d["run"]["turns"] = json!(0)),
        ("too many turns", &|d| d["run"]["turns"] = json!(101)),
        ("a kind of run there is not", &|d| {
            d["run"]["kind"] = json!("league")
        }),
    ];
    let of_a_pod: [(&str, Spoil); 5] = [
        ("no packs to a seat", &|d| {
            let pod = d["run"]["pod"].as_object_mut().unwrap();
            let packs = if pod.contains_key("packs") {
                "packs"
            } else {
                "rounds"
            };
            pod.insert(packs.to_owned(), json!(0));
        }),
        ("no seats", &|d| {
            let pod = d["run"]["pod"].as_object_mut().unwrap();
            let sealed = pod.contains_key("seats");
            let (seats, none) = if sealed {
                ("seats", json!(0))
            } else {
                ("policies", json!([]))
            };
            pod.insert(seats.to_owned(), none);
        }),
        ("a way of dealing there is not", &|d| {
            d["run"]["pod"]["mode"] = json!("grid")
        }),
        ("no recipe", &|d| {
            drop(d["run"].as_object_mut().unwrap().remove("recipe"))
        }),
        ("a count below zero", &|d| {
            d["run"]["at_least"] = json!([-1])
        }),
    ];
    let of_a_matchup: [(&str, Spoil); 4] = [
        ("a list without a policy", &|d| {
            d["run"]["policies"].as_array_mut().unwrap().pop();
        }),
        ("five seats", &|d| {
            let opponents = match d["run"]["opponent"].take() {
                Value::Array(opponents) => opponents,
                one => vec![one],
            };
            let more = opponents
                .iter()
                .cycle()
                .take(4)
                .cloned()
                .collect::<Vec<_>>();
            d["run"]["opponent"] = Value::Array(more);
            let policies = d["run"]["policies"].as_array_mut().unwrap();
            policies.resize(5, policies[0].clone());
        }),
        ("no turns", &|d| d["run"]["turns"] = json!(0)),
        ("no opponent", &|d| {
            drop(d["run"].as_object_mut().unwrap().remove("opponent"))
        }),
    ];
    let examples = [
        ("draws.json", &of_a_game[..]),
        ("goldfish.json", &of_a_game[..]),
        ("matchup.json", &of_a_matchup[..]),
        ("sealed.json", &of_a_pod[..]),
        ("draft.json", &of_a_pod[..]),
        ("rochester.json", &of_a_pod[..]),
        ("winston.json", &of_a_pod[..]),
        ("fab-goldfish.json", &of_a_game[..]),
        ("fab-draws.json", &of_a_game[..]),
        ("fab-matchup.json", &of_a_matchup[..]),
        ("commander.json", &of_a_matchup[..]),
    ];
    let mut checked = 0;
    for (name, of_its_kind) in examples {
        let text = fs::read_to_string(contracts().join("examples").join(name)).unwrap();
        let example: Value = serde_json::from_str(&text).unwrap();
        assert!(schema.is_valid(&example), "{name} does not fit the schema");
        assert!(Experiment::read(&text).is_ok(), "{name} is not read");
        for (what, spoil) in always.iter().chain(of_its_kind) {
            let mut bad = example.clone();
            spoil(&mut bad);
            assert!(
                !schema.is_valid(&bad),
                "the schema accepts {what} in {name}"
            );
            assert!(
                Experiment::read(&bad.to_string()).is_err(),
                "the reader accepts {what} in {name}"
            );
            checked += 1;
        }
    }
    // A definition of each version before is read, with the licence those versions gave.
    let older = [
        ("draws.json", "0.2.0"),
        ("matchup.json", "0.3.0"),
        ("commander.json", "0.4.0"),
    ];
    for (name, version) in older {
        let text = fs::read_to_string(contracts().join("examples").join(name)).unwrap();
        let mut older: Value = serde_json::from_str(&text).unwrap();
        older["schema_version"] = json!(version);
        older["license"] = json!("CC0-1.0");
        assert!(schema.is_valid(&older) && Experiment::read(&older.to_string()).is_ok());
    }
    // The cube's recipe is a format document, which has a schema of its own in the core.
    let format = read(contracts().join("../../core/contracts/format/format.schema.json"));
    let format = jsonschema::validator_for(&format).expect("the format schema is a schema");
    let cube = read(contracts().join("examples/formats/pocket-cube.json"));
    assert!(
        format.is_valid(&cube),
        "the example cube is not a format document"
    );
    println!(
        "✓ The eleven examples fit the schema, {checked} spoilt definitions are refused by the schema and by the reader, and the example cube is a format document."
    );
}
