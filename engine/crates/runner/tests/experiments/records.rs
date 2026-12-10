//! What every run writes: the same files on any number of threads, and a folder whose
//! record names every file in it; and the record of a game a person plays.

use std::fs;

use riffle_engine::environment::{self, Table};
use riffle_engine_runner::game::{self, Context};

use crate::support::*;

#[test]
fn the_same_seed_and_definition_give_the_same_files_on_any_number_of_threads() {
    let examples = [
        ("draws.json", 60_000),
        ("goldfish.json", 400),
        ("sealed.json", 20_000),
        ("draft.json", 4_000),
        ("rochester.json", 4_000),
        ("winston.json", 4_000),
        ("fab-goldfish.json", 200),
        ("fab-draws.json", 20_000),
    ];
    for (name, games) in examples {
        let (mut experiment, inputs) = example(name);
        experiment.games = games;
        let written = |experiment: &Experiment, threads: usize| {
            let out = folder(&format!("threads-{name}-{threads}"));
            let results = run(experiment, &inputs, threads).expect("the example runs");
            write(&results, &out, &made(threads)).expect("the folder is written");
            [ESTIMATES, EXPERIMENT].map(|file| fs::read(out.join(file)).expect("the file is there"))
        };
        let one = written(&experiment, 1);
        for threads in [2, 3, 8] {
            assert!(
                written(&experiment, threads) == one,
                "{name} differs between 1 thread and {threads}"
            );
        }
        experiment.seed += 1;
        assert!(
            written(&experiment, 1) != one,
            "{name} is the same under another seed"
        );
        println!(
            "✓ {name} gives byte-identical estimates and description on 1, 2, 3, and 8 threads."
        );
    }
}

#[test]
fn a_run_folder_holds_the_tables_its_record_names() {
    let (mut experiment, inputs) = example("draws.json");
    experiment.games = 10_000;
    let out = folder("record");
    let results = run(&experiment, &inputs, THREADS).expect("the example runs");
    let id = write(&results, &out, &made(THREADS)).expect("the folder is written");
    let record = fs::read(out.join(RECORD)).expect("the record is there");
    assert_eq!(
        id,
        sha256(&record),
        "the run's id is the SHA-256 of its record"
    );
    let record: Value = serde_json::from_slice(&record).expect("the record is JSON");
    let graph = record["@graph"].as_array().expect("the record has a graph");
    for file in [ESTIMATES, EXPERIMENT] {
        let digest = sha256(&fs::read(out.join(file)).expect("the file is there"));
        let named = graph
            .iter()
            .find(|entity| entity["@id"] == file)
            .expect("the record names the file");
        assert_eq!(named["sha256"], digest, "{file}");
    }
    let about: Value = serde_json::from_slice(&fs::read(out.join(EXPERIMENT)).unwrap()).unwrap();
    assert_eq!(about["results"][0]["rows"], results.rows.len());
    assert_eq!(about["definition"]["seed"], experiment.seed);
    let again = write(&results, &out, &made(THREADS));
    assert!(
        again.is_err_and(|problem| problem.contains("not empty")),
        "a folder with a run in it is refused"
    );
}

/// A Magic goldfish game a person plays, with twenty Mountains and twenty Lightning Bolts.
fn table() -> Table {
    let behaviours = contracts().join("../behaviours/mtg");
    let document = |item: &str| -> Value {
        let path = behaviours.join(format!("{item}.json"));
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };
    let deck =
        json!([{"item_id": "mountain", "count": 20}, {"item_id": "lightning-bolt", "count": 20}]);
    serde_json::from_value(json!({
        "seats": [{"deck": deck, "plays": {"policy": "person"}}],
        "behaviours": [document("mountain"), document("lightning-bolt")],
        "turns": 3,
        "goldfish": true,
    }))
    .unwrap()
}

#[test]
fn a_game_a_person_plays_is_recorded_with_every_choice_made() {
    let played = riffle_engine_runner::played("mtg").unwrap();
    let mut observed = environment::reset(played, 9, table()).unwrap();
    while !observed.over {
        observed = environment::step(played, observed.state.clone(), 0).unwrap();
    }
    let release = |dataset: &str| json!({"dataset": dataset, "version": "fixture.2", "manifest_sha256": "c".repeat(64)});
    let mut given = json!({
        "name": "A playtest",
        "description": "Twenty Mountains and twenty Lightning Bolts, played out alone.",
        "releases": {"catalog": release("catalog"), "behaviours": release("behaviours")},
        "started": 1_796_169_600,
        "ended": 1_796_169_660,
    });
    let context: Context = serde_json::from_value(given.clone()).unwrap();
    given["license"] = json!("CC0-1.0");
    assert!(
        serde_json::from_value::<Context>(given).is_err(),
        "a caller cannot choose the licence"
    );
    let recorded =
        game::folder(played, observed.state.clone(), &context).expect("the game is recorded");
    let files = &recorded.files;
    assert_eq!(recorded.id, sha256(files[RECORD].as_bytes()));
    let record: Value = serde_json::from_str(&files[RECORD]).unwrap();
    let graph = record["@graph"].as_array().unwrap();
    let root = graph.iter().find(|entity| entity["@id"] == "./").unwrap();
    assert_eq!(root["license"], LICENSE, "the runner gives the licence");
    for file in [game::GAME, game::CHOICES] {
        let named = graph.iter().find(|entity| entity["@id"] == file);
        let named = named.unwrap_or_else(|| panic!("the record names {file}"));
        assert_eq!(named["sha256"], sha256(files[file].as_bytes()), "{file}");
    }
    let about: Value = serde_json::from_str(&files[game::GAME]).unwrap();
    assert_eq!(about["choices_log"], game::CHOICES);
    assert_eq!(about["seats"][0]["policy"], json!(["person", "1"]));
    assert_eq!(
        (&about["over"], &about["lowest_status"]),
        (&json!(true), &json!("tested"))
    );
    let choices: Vec<Value> = serde_json::from_str(&files[game::CHOICES]).unwrap();
    assert_eq!(choices.len(), observed.log.len());
    assert!(
        choices.len() > 3,
        "the person chose {} times",
        choices.len()
    );

    let begun = environment::reset(played, 9, table()).unwrap();
    let unfinished = game::folder(played, begun.state, &context).unwrap();
    let about: Value = serde_json::from_str(&unfinished.files[game::GAME]).unwrap();
    assert_eq!(
        about["over"], false,
        "a game in progress is recorded as it stands"
    );

    let mut old = observed.state;
    old.version = "0.0.1".to_owned();
    let refused = game::folder(played, old, &context).unwrap_err();
    assert_eq!(refused.code, "engine.state_invalid");
    println!(
        "✓ A game played one decision at a time was recorded with its {} choices, the record \
         naming its files by their digests, and a game in progress was recorded as it stood.",
        choices.len()
    );
}

#[test]
fn an_experiment_s_seats_are_policies_and_log_no_choices() {
    let (mut experiment, inputs) = example("goldfish.json");
    experiment.games = 20;
    let results = run(&experiment, &inputs, THREADS).unwrap();
    assert_eq!(results.about.choices_log, None);
}
