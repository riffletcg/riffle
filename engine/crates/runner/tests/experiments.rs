//! The example experiments run from their files: the same results on any number of
//! threads, estimates that agree with the exact values, lists whose answers can be worked
//! by hand, and the refusals.

use std::fs;
use std::path::{Path, PathBuf};

use riffle_engine::Problem;
use riffle_engine_runner::definition::Kind;
use riffle_engine_runner::files::{ESTIMATES, EXPERIMENT, Made, read, write};
use riffle_engine_runner::record::{RECORD, sha256};
use riffle_engine_runner::{Experiment, Inputs, Results, Row, run};
use serde_json::{Value, json};

const THREADS: usize = 4;

fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts")
}

fn example(name: &str) -> (Experiment, Inputs) {
    read(&contracts().join("examples").join(name)).expect("the example reads")
}

/// The goldfish example with another list, policy table, and set of outcomes.
fn goldfish(
    list: &str,
    keep: Value,
    outcomes: Value,
    turns: u32,
    games: u64,
) -> (Experiment, Inputs) {
    let (experiment, mut inputs) = example("goldfish.json");
    let mut definition = serde_json::to_value(&experiment).expect("a definition is JSON");
    definition["games"] = json!(games);
    definition["run"]["turns"] = json!(turns);
    definition["run"]["policy"]["keep"] = keep;
    definition["run"]["outcomes"] = outcomes;
    inputs.list = list.to_owned();
    (
        Experiment::read(&definition.to_string()).expect("the definition reads"),
        inputs,
    )
}

/// A folder of this test's own, empty.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn made(threads: usize) -> Made {
    Made {
        started: 1_796_169_600,
        ended: 1_796_169_601,
        threads,
    }
}

fn rows<'a>(results: &'a Results, statistic: &str, subject: &str) -> Vec<&'a Row> {
    results
        .rows
        .iter()
        .filter(|row| row.statistic == statistic && row.subject == subject)
        .collect()
}

fn values(rows: &[&Row]) -> Vec<Option<f64>> {
    rows.iter().map(|row| row.value).collect()
}

#[test]
fn the_same_seed_and_definition_give_the_same_files_on_any_number_of_threads() {
    let examples = [
        ("draws.json", 60_000),
        ("goldfish.json", 400),
        ("sealed.json", 20_000),
        ("draft.json", 4_000),
        ("fab-goldfish.json", 200),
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

#[test]
fn the_draws_example_agrees_with_its_exact_values() {
    let (mut experiment, inputs) = example("draws.json");
    experiment.games = 200_000;
    let results = run(&experiment, &inputs, THREADS).expect("the example runs");
    let checks = &results.about.exact_checks;
    assert!(
        results.rows.iter().all(|row| row.exact_value.is_some()),
        "every draws estimate has an exact value"
    );
    assert!(checks.passed, "{checks:?}");
    assert_eq!(checks.checked + checks.certain, results.rows.len() as u64);

    // A list with four more lands than the one the exact values are worked from: the
    // check must fail, or it checks nothing.
    let mut wrong = run(&experiment, &inputs, THREADS)
        .expect("the example runs")
        .rows;
    let heavier = inputs
        .list
        .replace("12 Mountain", "16 Mountain")
        .replace("4 Guttersnipe\n", "");
    let other = run(
        &experiment,
        &Inputs {
            list: heavier,
            ..inputs
        },
        THREADS,
    )
    .expect("the other list runs");
    for (row, estimate) in wrong.iter_mut().zip(&other.rows) {
        (row.value, row.interval_low, row.interval_high) = (
            estimate.value,
            estimate.interval_low,
            estimate.interval_high,
        );
    }
    let failed = riffle_engine_runner::exact::check(&mut wrong);
    assert!(
        !failed.passed && failed.outside > failed.allowed,
        "{failed:?}"
    );
    println!(
        "✓ {} of {} exact values lie outside their intervals, with {} allowed; with another list's estimates, {} do.",
        checks.outside, checks.checked, checks.allowed, failed.outside
    );
}

/// The chance that `seen` cards from a deck of 60 with 24 lands hold a land.
fn a_land_among(seen: u32) -> f64 {
    1.0 - (0..seen)
        .map(|drawn| f64::from(36 - drawn) / f64::from(60 - drawn))
        .product::<f64>()
}

#[test]
fn a_land_drop_by_each_turn_matches_the_exact_chance_of_a_land_seen() {
    let list = fs::read_to_string(contracts().join("examples/lists/red-green.txt")).unwrap();
    for on_the_play in [true, false] {
        let (mut experiment, inputs) = goldfish(
            &list,
            json!([[0, 7]]),
            json!([{"lands": 1}, {"lands": 2}]),
            5,
            3_000,
        );
        let Kind::Goldfish(setup) = &mut experiment.run else {
            unreachable!()
        };
        setup.on_the_play = on_the_play;
        let results = run(&experiment, &inputs, THREADS).expect("the games run");
        let drops = rows(&results, "outcome_by_turn", "lands>=1");
        for (turn, row) in (1..).zip(&drops) {
            let seen = if on_the_play { 6 + turn } else { 7 + turn };
            let exact = row
                .exact_value
                .expect("a first land drop has an exact value");
            assert!(
                (exact - a_land_among(seen)).abs() < 1e-12,
                "turn {turn}: {exact}"
            );
        }
        assert_eq!(drops.len(), 5);
        // The second land drop is not "two lands seen": a land drawn after the first
        // drop was missed is played a turn late.
        assert!(
            rows(&results, "outcome_by_turn", "lands>=2")
                .iter()
                .all(|row| row.exact_value.is_none())
        );
        let checks = &results.about.exact_checks;
        assert!(checks.passed && checks.checked >= 5, "{checks:?}");
        let seat = if on_the_play {
            "on the play"
        } else {
            "on the draw"
        };
        println!(
            "✓ {seat}, {} of {} exact values lie outside their intervals, with {} allowed.",
            checks.outside, checks.checked, checks.allowed
        );
    }
}

#[test]
fn the_kept_hands_match_the_exact_mulligan_table() {
    let list = fs::read_to_string(contracts().join("examples/lists/red-green.txt")).unwrap();
    let (experiment, inputs) =
        goldfish(&list, json!([[2, 5], [2, 5], [1, 5]]), json!([]), 1, 6_000);
    let results = run(&experiment, &inputs, THREADS).expect("the games run");
    let kept = rows(&results, "kept_by_look", "lands");
    assert_eq!(
        kept.len(),
        4,
        "three looks of the table and a last that keeps anything"
    );
    assert!(kept.iter().all(|row| row.exact_value.is_some()));
    assert_eq!(kept[3].value, Some(1.0));
    let checks = &results.about.exact_checks;
    assert!(
        checks.passed && checks.checked == 3 && checks.certain == 1,
        "{checks:?}"
    );
}

#[test]
fn a_deck_of_only_lands_gives_answers_worked_by_hand() {
    // Every hand holds seven lands, more than the table keeps, so the pilot takes three
    // mulligans and keeps four cards at the fourth look. It plays a land every turn and
    // never deals damage.
    let outcomes = json!([{"lands": 3}, {"damage": 1}]);
    let (experiment, inputs) = goldfish(
        "40 Mountain\n",
        json!([[2, 5], [2, 5], [1, 5]]),
        outcomes,
        4,
        50,
    );
    let results = run(&experiment, &inputs, THREADS).expect("the games run");
    let third_land = values(&rows(&results, "outcome_by_turn", "lands>=3"));
    assert_eq!(third_land, [Some(0.0), Some(0.0), Some(1.0), Some(1.0)]);
    let mean = rows(&results, "outcome_mean_turn", "lands>=3")[0];
    assert_eq!(
        (mean.value, mean.n, mean.interval_low, mean.interval_high),
        (Some(3.0), 50, Some(3.0), Some(3.0))
    );
    assert_eq!(
        values(&rows(&results, "outcome_by_turn", "damage>=1")),
        [Some(0.0); 4]
    );
    let never = rows(&results, "outcome_mean_turn", "damage>=1")[0];
    assert_eq!(
        (never.value, never.n, never.interval_low),
        (None, 0, None),
        "a mean of no games is unknown"
    );
    assert_eq!(
        values(&rows(&results, "kept_by_look", "lands")),
        [Some(0.0), Some(0.0), Some(0.0), Some(1.0)]
    );
    let checks = &results.about.exact_checks;
    assert!(
        checks.passed && checks.certain == 4 && checks.certain_wrong == 0,
        "{checks:?}"
    );
}

#[test]
fn a_burn_deck_deals_its_damage_on_the_turn_it_plays_its_first_land() {
    // Four Mountains and thirty-six Lightning Bolts, and a pilot who keeps every hand.
    // Seven cards hold at most four Mountains, so the hand always has a Bolt: the first
    // Bolt is cast, and the first three damage dealt, on the turn of the first land,
    // which has an exact chance.
    let outcomes = json!([{"lands": 1}, {"damage": 3}, {"cast": "Lightning Bolt"}]);
    let (experiment, inputs) = goldfish(
        "4 Mountain\n36 Lightning Bolt\n",
        json!([[0, 7]]),
        outcomes,
        4,
        400,
    );
    let results = run(&experiment, &inputs, THREADS).expect("the games run");
    let land = rows(&results, "outcome_by_turn", "lands>=1");
    assert!(land.iter().all(|row| row.exact_value.is_some()));
    assert_eq!(
        values(&land),
        values(&rows(&results, "outcome_by_turn", "damage>=3"))
    );
    assert_eq!(
        values(&land),
        values(&rows(&results, "outcome_by_turn", "cast:Lightning Bolt"))
    );
    assert!(
        land[0]
            .value
            .is_some_and(|share| share > 0.4 && share < 0.7),
        "the exact chance on turn 1 is 0.552"
    );
    assert!(results.about.exact_checks.passed);
}

#[test]
fn a_run_is_refused_when_its_behaviours_cannot_be_trusted() {
    let (experiment, inputs) = example("goldfish.json");
    let quick = |change: &dyn Fn(&mut Value, &mut Inputs)| {
        let mut definition = serde_json::to_value(&experiment).unwrap();
        definition["games"] = json!(20);
        let mut inputs = inputs.clone();
        change(&mut definition, &mut inputs);
        run(
            &Experiment::read(&definition.to_string()).unwrap(),
            &inputs,
            THREADS,
        )
    };
    // The manifest says each item's status, so a change to a document is made there too.
    let listed = |inputs: &mut Inputs, status: Option<&str>| {
        let behaviours = inputs.behaviours.as_mut().unwrap();
        let mut manifest: Value = serde_json::from_str(&behaviours.manifest).unwrap();
        let items = manifest["items"].as_object_mut().unwrap();
        match status {
            Some(status) => items.insert("lightning-bolt".to_owned(), json!(status)),
            None => items.remove("lightning-bolt"),
        };
        behaviours.manifest = manifest.to_string();
    };
    let demote = |inputs: &mut Inputs| {
        let documents = &mut inputs.behaviours.as_mut().unwrap().documents;
        let bolt = documents
            .get_mut("lightning-bolt.json")
            .expect("the release has Lightning Bolt");
        *bolt = bolt.replace("\"status\": \"tested\"", "\"status\": \"executes\"");
        listed(inputs, Some("executes"));
    };
    assert!(quick(&|_, _| ()).is_ok(), "the example runs as it is");

    let below = quick(&|_, inputs| demote(inputs)).expect_err("an untested behaviour is refused");
    assert_eq!(below.code, "run.coverage_below");
    assert_eq!(
        below.params["items"],
        json!([{"item_id": "lightning-bolt", "status": "executes"}])
    );

    let partial = quick(&|definition, inputs| {
        definition["coverage"] = json!({"partial": true});
        demote(inputs);
    })
    .expect("a partial run goes ahead");
    let coverage = serde_json::to_value(&partial.about.coverage).unwrap();
    let expected = json!({"required_status": "tested", "partial": true, "items_below": [{"item_id": "lightning-bolt", "status": "executes"}]});
    assert_eq!(coverage, expected, "a partial run says what it ran with");

    let lower = quick(&|definition, inputs| {
        definition["coverage"] = json!({"required_status": "executes"});
        demote(inputs);
    })
    .expect("a run that asks for less goes ahead");
    assert!(!lower.about.coverage.partial && lower.about.coverage.items_below.is_empty());

    let missing = quick(&|definition, inputs| {
        definition["coverage"] = json!({"partial": true});
        inputs
            .behaviours
            .as_mut()
            .unwrap()
            .documents
            .remove("lightning-bolt.json");
        listed(inputs, None);
    })
    .expect_err("an item with no behaviour cannot be played, partial or not");
    assert_eq!(missing.code, "run.items_without_behaviour");
    assert_eq!(
        missing.params["items"],
        json!([{"item_id": "lightning-bolt", "status": null}])
    );

    let other_catalog =
        quick(&|_, inputs| inputs.catalog.push('\n')).expect_err("another catalog is refused");
    assert_eq!(other_catalog.code, "run.release_mismatch");

    let unlisted = quick(&|_, inputs| listed(inputs, Some("executes")))
        .expect_err("a manifest that differs from its documents is refused");
    assert_eq!(unlisted.code, "run.behaviours_invalid");
    assert!(
        unlisted.to_string().contains("not the documents'"),
        "{unlisted}"
    );

    let none = quick(&|_, inputs| inputs.behaviours = None).expect_err("a game needs behaviours");
    assert_eq!(none.to_string(), r#"run.input_missing input="behaviours""#);

    let unknown = quick(&|_, inputs| inputs.list.push_str("4 Storm Crow\n"))
        .expect_err("an unknown card is refused");
    assert_eq!(unknown.code, "run.list_invalid");
    assert_eq!(unknown.params["code"], "list.name_unknown");
}

/// A change to an example before it is read: to its definition, and to what it reads.
type Change<'a> = &'a dyn Fn(&mut Value, &mut Inputs);

/// An example with a change made to it, run.
fn changed(name: &str, games: u64, change: Change) -> Result<Results, Problem> {
    let (experiment, mut inputs) = example(name);
    let mut definition = serde_json::to_value(&experiment).expect("a definition is JSON");
    definition["games"] = json!(games);
    change(&mut definition, &mut inputs);
    let experiment = Experiment::read(&definition.to_string())?;
    run(&experiment, &inputs, THREADS)
}

/// The format document of the cube examples with a change made to it.
fn recipe(inputs: &mut Inputs, change: &dyn Fn(&mut Value)) {
    let document = inputs.format.as_ref().expect("a draft reads a format");
    let mut document: Value = serde_json::from_str(document).expect("the format is JSON");
    change(&mut document);
    inputs.format = Some(document.to_string());
}

const FOUR_RANDOM: &str = r#"[{"name": "random", "version": "1"}, {"name": "random", "version": "1"},
    {"name": "random", "version": "1"}, {"name": "random", "version": "1"}]"#;

fn random_seats(definition: &mut Value, _: &mut Inputs) {
    definition["run"]["pod"]["policies"] = serde_json::from_str(FOUR_RANDOM).unwrap();
}

#[test]
fn sealed_pools_and_pools_drafted_at_random_agree_with_their_exact_values() {
    let games = 200_000;
    let runs: [(&str, Change); 2] = [("sealed.json", &|_, _| ()), ("draft.json", &random_seats)];
    for (name, change) in runs {
        let results = changed(name, games, change).expect("the pods are dealt");
        let checks = &results.about.exact_checks;
        assert!(
            results.rows.iter().all(|row| row.exact_value.is_some()),
            "every estimate of {name} has an exact value"
        );
        assert!(checks.passed && checks.checked == 54, "{checks:?}");

        // A cube with four more creatures than the one the exact values are worked from:
        // the check must fail, or it checks nothing.
        let other = changed(name, games, &|definition, inputs| {
            change(definition, inputs);
            inputs.list = inputs
                .list
                .replace("2 Lightning Bolt\n2 Giant Growth\n", "4 Grizzly Bears\n");
        })
        .expect("the other cube is dealt");
        let mut wrong = results.rows.clone();
        for (row, estimate) in wrong.iter_mut().zip(&other.rows) {
            (row.value, row.interval_low, row.interval_high) = (
                estimate.value,
                estimate.interval_low,
                estimate.interval_high,
            );
        }
        let failed = riffle_engine_runner::exact::check(&mut wrong);
        assert!(
            !failed.passed && failed.outside > failed.allowed,
            "{failed:?}"
        );
        println!(
            "✓ {name}: {} of {} exact values lie outside their intervals, with {} allowed; with another cube's estimates, {} do.",
            checks.outside, checks.checked, checks.allowed, failed.outside
        );
    }
}

#[test]
fn a_draft_with_a_seat_that_chooses_has_exact_values_for_its_packs_only() {
    let results = changed("draft.json", 20_000, &|_, _| ()).expect("the pods are dealt");
    for row in &results.rows {
        assert_eq!(
            row.exact_value.is_some(),
            row.statistic == "pack_exactly",
            "{}",
            row.sentence()
        );
    }
    let checks = &results.about.exact_checks;
    assert!(checks.passed && checks.checked == 18, "{checks:?}");
    // The seat that takes creatures first holds four of them more often than any other.
    let four = |seat| {
        let pools = rows(&results, "pool_at_least", "creatures").into_iter();
        let asked = pools.filter(|row| row.turn == Some(seat) && row.count == Some(4));
        values(&asked.collect::<Vec<_>>())[0]
    };
    assert!((0..3).all(|seat| four(seat) < four(3)));
}

#[test]
fn a_draft_records_its_seats_with_their_policies_and_its_format_document() {
    let (mut experiment, inputs) = example("draft.json");
    experiment.games = 1_000;
    let out = folder("draft-record");
    let results = run(&experiment, &inputs, THREADS).expect("the example runs");
    write(&results, &out, &made(THREADS)).expect("the folder is written");
    let about: Value = serde_json::from_slice(&fs::read(out.join(EXPERIMENT)).unwrap()).unwrap();
    let document = sha256(inputs.format.as_ref().unwrap().as_bytes());
    let list = sha256(inputs.list.as_bytes());
    assert_eq!(
        about["format"],
        json!({"format": "pocket-cube", "version": "1.0.0", "sha256": document})
    );
    let seats = about["seats"].as_array().expect("the run has seats");
    assert_eq!(seats.len(), 4);
    for (number, seat) in seats.iter().enumerate() {
        assert_eq!(seat["seat"], number);
        assert_eq!(seat["list_sha256"], list);
        assert_eq!(seat["format"], "pocket-cube");
        assert_eq!(seat["cards"], 64);
    }
    assert_eq!(
        seats[0]["policy"],
        json!({"name": "random", "version": "1"})
    );
    assert_eq!(
        seats[3]["policy"],
        json!({"name": "first-of-groups", "version": "1", "groups": ["creatures", "lands"]})
    );
    let record: Value = serde_json::from_slice(&fs::read(out.join(RECORD)).unwrap()).unwrap();
    let graph = record["@graph"].as_array().expect("the record has a graph");
    let read = graph
        .iter()
        .find(|entity| entity["@id"] == format!("#sha256-{document}"))
        .expect("the record names the format document");
    assert_eq!(
        (&read["name"], &read["version"]),
        (&json!("format"), &json!("1.0.0"))
    );

    let sealed = changed("sealed.json", 100, &|_, _| ()).expect("the example runs");
    let seats = &sealed.about.seats;
    assert!(seats.len() == 4 && seats.iter().all(|seat| seat.policy.is_none()));
}

#[test]
fn a_voucher_in_a_pool_is_exchanged_for_a_card_of_the_sheet_it_opens() {
    // Lotus Petal is the cube's only card with no mana value that is not a land. Here it
    // is a voucher for a land, so packs hold it and pools never do.
    let results = changed("sealed.json", 2_000, &|definition, inputs| {
        definition["run"]["groups"] = json!({"petals": "mv=0 -t:land"});
        definition["run"]["at_least"] = json!([1]);
        recipe(inputs, &|document| {
            document["packs"] = json!({
                "sheets": [{"name": "spells", "where": "-t:land"}, {"name": "lands", "where": "t:land"}],
                "slots": [{"count": 4, "sheets": [{"sheet": "spells", "weight": 1}]}],
                "vouchers": [{"item": "lotus-petal", "opens": "lands"}]
            });
        });
    })
    .expect("the pods are dealt");
    let packs = rows(&results, "pack_exactly", "petals");
    assert!(
        packs[1].value.is_some_and(|share| share > 0.1),
        "packs hold the voucher"
    );
    assert!(packs.iter().all(|row| row.exact_value.is_some()));
    let pools = rows(&results, "pool_at_least", "petals");
    assert_eq!(values(&pools), [Some(0.0); 4]);
    assert!(pools.iter().all(|row| row.exact_value.is_none()));
}

#[test]
fn a_draft_is_refused_when_its_recipe_cannot_be_read_or_dealt() {
    let sheets = |sheets: Value| {
        move |_: &mut Value, inputs: &mut Inputs| {
            recipe(inputs, &|document| {
                document["packs"]["sheets"] = sheets.clone()
            })
        }
    };
    let on_two =
        sheets(json!([{"name": "cube", "where": "mv>=0"}, {"name": "lands", "where": "t:land"}]));
    let stray = sheets(json!([{"name": "cube", "where": "mv>=0", "items": ["black-lotus"]}]));
    let twice = sheets(json!([{"name": "cube", "where": "mv>=0"}, {"name": "cube"}]));
    let unread = sheets(json!([{"name": "cube", "where": "power>"}]));
    let refusals: [(&str, &str, Change, &str); 12] = [
        (
            "more packs than the cube has cards for",
            "sealed.json",
            &|definition, _| definition["run"]["pod"]["seats"] = json!(5),
            r#"run.recipe_undealable reason={"code":"draft.sheet_short","params":{"holds":64,"needed":75,"packs":15,"sheet":"cube"}}"#,
        ),
        (
            "no format document",
            "sealed.json",
            &|_, inputs| inputs.format = None,
            r#"run.input_missing input="format""#,
        ),
        (
            "a document that is not a format",
            "sealed.json",
            &|_, inputs| {
                recipe(inputs, &|document| {
                    document["packs"]["slots"][0]["count"] = json!("five")
                })
            },
            r#"run.format_invalid code="format.invalid" path="/packs/slots/0/count""#,
        ),
        (
            "a format with no recipe",
            "sealed.json",
            &|_, inputs| {
                recipe(inputs, &|document| {
                    drop(document.as_object_mut().unwrap().remove("packs"))
                })
            },
            r#"run.recipe_missing format="pocket-cube""#,
        ),
        (
            "another format than the one named",
            "sealed.json",
            &|definition, _| definition["format"] = json!("vintage-cube"),
            r#"run.format_mismatch format="pocket-cube" named="vintage-cube""#,
        ),
        (
            "a card on two sheets",
            "sealed.json",
            &on_two,
            r#"run.item_on_two_sheets item_id="plains" sheets=["cube","lands"]"#,
        ),
        (
            "a sheet that lists a card the cube lacks",
            "sealed.json",
            &stray,
            r#"run.item_outside_cube item_id="black-lotus" sheet="cube""#,
        ),
        (
            "two sheets of one name",
            "sealed.json",
            &twice,
            r#"run.sheet_twice sheet="cube""#,
        ),
        (
            "a sheet that is not a search expression",
            "sealed.json",
            &unread,
            r#"run.search_invalid codes="#,
        ),
        (
            "a slot that draws from no sheet of the recipe",
            "sealed.json",
            &|_, inputs| {
                recipe(inputs, &|document| {
                    document["packs"]["slots"][0]["sheets"][0]["sheet"] = json!("rares")
                })
            },
            r#"run.sheet_unknown sheet="rares""#,
        ),
        (
            "a voucher that is not in the cube",
            "sealed.json",
            &|_, inputs| {
                recipe(inputs, &|document| {
                    document["packs"]["vouchers"] =
                        json!([{"item": "black-lotus", "opens": "cube"}])
                })
            },
            r#"run.item_outside_cube item_id="black-lotus""#,
        ),
        (
            "a policy there is not",
            "draft.json",
            &|definition, _| definition["run"]["pod"]["policies"][0]["name"] = json!("rare-first"),
            r#"run.policy_unknown name="rare-first""#,
        ),
    ];
    for (what, name, change, message) in refusals {
        let problem = changed(name, 20, change).expect_err(what);
        assert!(problem.to_string().contains(message), "{what}: {problem}");
    }
    println!(
        "✓ {} drafts that cannot be read or dealt are refused, each with its reason.",
        refusals.len()
    );
}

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
            d["run"]["pod"]["mode"] = json!("rochester")
        }),
        ("no recipe", &|d| {
            drop(d["run"].as_object_mut().unwrap().remove("recipe"))
        }),
        ("a count below zero", &|d| {
            d["run"]["at_least"] = json!([-1])
        }),
    ];
    let of_a_matchup: [(&str, Spoil); 3] = [
        ("one seat", &|d| {
            d["run"]["policies"].as_array_mut().unwrap().pop();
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
        ("fab-goldfish.json", &of_a_game[..]),
        ("fab-matchup.json", &of_a_matchup[..]),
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
    // The cube's recipe is a format document, which has a schema of its own in the core.
    let format = read(contracts().join("../../core/contracts/format/format.schema.json"));
    let format = jsonschema::validator_for(&format).expect("the format schema is a schema");
    let cube = read(contracts().join("examples/formats/pocket-cube.json"));
    assert!(
        format.is_valid(&cube),
        "the example cube is not a format document"
    );
    println!(
        "✓ The seven examples fit the schema, {checked} spoilt definitions are refused by the schema and by the reader, and the example cube is a format document."
    );
}

/// The matchup example with other seats and fewer games.
fn matchup(policies: Value, games: u64) -> (Experiment, Inputs) {
    let (experiment, inputs) = example("matchup.json");
    let mut definition = serde_json::to_value(&experiment).expect("a definition is JSON");
    definition["games"] = json!(games);
    definition["run"]["policies"] = policies;
    (Experiment::read(&definition.to_string()).unwrap(), inputs)
}

#[test]
fn a_matchup_counts_every_game_once_on_any_number_of_threads_and_names_both_lists() {
    let random = json!([{"name": "random", "version": "1"}, {"name": "random", "version": "1"}]);
    let (experiment, inputs) = matchup(random, 12);
    let one = run(&experiment, &inputs, 1).expect("the matchup runs");
    let four = run(&experiment, &inputs, THREADS).unwrap();
    assert_eq!(one.rows, four.rows, "the threads do not change the results");

    let count = |statistic, subject| rows(&one, statistic, subject)[0].successes.unwrap();
    let ended = count("won", "list") + count("won", "opponent") + count("drawn", "either");
    assert_eq!(ended, 12, "every game is won by one deck or drawn");
    let seats = &one.about.seats;
    assert_ne!(
        seats[0].list_sha256, seats[1].list_sha256,
        "each seat has its own list"
    );
    assert!(one.inputs.iter().any(|input| input.name == "opponent"));
    println!("A matchup of 12 games was counted once each, alike on 1 and {THREADS} threads.");
}

#[test]
fn a_matchup_is_refused_a_policy_it_does_not_have() {
    let unknown = json!([{"name": "random", "version": "1"}, {"name": "greedy", "version": "1"}]);
    let (experiment, inputs) = matchup(unknown, 2);
    let refused = run(&experiment, &inputs, 1).expect_err("there is no greedy policy");
    assert_eq!(refused.code, "run.policy_unknown");
    assert_eq!(refused.params["name"], "greedy");
    let (experiment, mut inputs) = matchup(
        json!([{"name": "random", "version": "1"}, {"name": "random", "version": "1"}]),
        2,
    );
    inputs.opponent = None;
    assert!(
        run(&experiment, &inputs, 1).unwrap_err().to_string()
            == r#"run.input_missing input="opponent""#
    );
}

/// Slow in a debug build: run it with `cargo test --release -p riffle-engine-runner --test
/// experiments -- --ignored`.
#[test]
#[ignore = "plays 24 searched games; run in a release build"]
fn a_search_wins_more_than_half_its_games_against_a_seat_that_chooses_at_random() {
    let seats = json!([
        {"name": "search", "version": "1", "playouts": 8},
        {"name": "random", "version": "1"}
    ]);
    let (experiment, inputs) = matchup(seats, 24);
    let results = run(&experiment, &inputs, 14).expect("the matchup runs");
    let won = rows(&results, "won", "list")[0];
    println!(
        "A search with 8 playouts a decision won {} of 24 games against a random seat, 95 % interval {:.2} to {:.2}.",
        won.successes.unwrap(),
        won.interval_low.unwrap(),
        won.interval_high.unwrap()
    );
    assert!(won.interval_low.unwrap() > 0.5);
}

#[test]
fn a_flesh_and_blood_deck_is_played_out_and_against_another_with_its_hero_and_arena() {
    let (mut experiment, inputs) = example("fab-goldfish.json");
    experiment.games = 200;
    let results = run(&experiment, &inputs, THREADS).expect("the goldfish runs");
    let by_turn = values(&rows(&results, "outcome_by_turn", "damage>=20"));
    assert!(by_turn.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(
        by_turn.last(),
        Some(&Some(1.0)),
        "a hero of 20 life falls in ten turns"
    );
    assert!(
        rows(&results, "kept_by_look", "lands").is_empty(),
        "Flesh and Blood has no mulligan"
    );
    assert_eq!(
        results.about.seats[0].cards, 44,
        "the hero, weapon, and equipment are read"
    );

    let (mut experiment, inputs) = example("fab-matchup.json");
    let Kind::Matchup(matchup) = &mut experiment.run else {
        panic!("the example is a matchup")
    };
    matchup.policies[0] =
        serde_json::from_value(json!({"name": "random", "version": "1"})).unwrap();
    experiment.games = 6;
    let results = run(&experiment, &inputs, THREADS).expect("the matchup runs");
    let count = |statistic, subject| rows(&results, statistic, subject)[0].successes.unwrap();
    let ended = count("won", "list") + count("won", "opponent") + count("drawn", "either");
    assert_eq!(ended, 6);
    println!(
        "✓ A Flesh and Blood deck was played out alone with its hero, weapon, and equipment, and in six \
         games against another deck."
    );
}

#[test]
fn a_flesh_and_blood_run_is_refused_what_the_game_lacks() {
    let refused = |change: &dyn Fn(&mut Value, &mut Inputs)| {
        let (experiment, mut inputs) = example("fab-goldfish.json");
        let mut definition = serde_json::to_value(&experiment).unwrap();
        change(&mut definition, &mut inputs);
        let experiment = Experiment::read(&definition.to_string()).unwrap();
        run(&experiment, &inputs, 1).unwrap_err().to_string()
    };
    assert_eq!(
        refused(&|d, _| d["run"]["policy"]["keep"] = json!([[2, 5]])),
        r#"run.mulligan_unsupported game="fab""#
    );
    assert_eq!(
        refused(&|d, _| d["run"]["outcomes"] = json!([{"lands": 1}])),
        r#"run.outcome_unsupported game="fab" outcome="lands>=1""#
    );
    assert!(
        refused(&|d, _| d["run"]["policy"] = json!({"name": "curve", "version": "2", "keep": []}))
            .starts_with(r#"run.policy_unknown name="curve""#)
    );
    assert_eq!(
        refused(&|_, inputs| inputs.list = inputs.list.replace("Hero: Brisk Recruit\n", "")),
        "run.heroes_invalid heroes=0"
    );
    assert_eq!(
        refused(&|d, _| d["game"] = json!("ygo")),
        r#"run.game_unsupported game="ygo" plays=["mtg","fab"]"#
    );
    println!(
        "✓ A Flesh and Blood run is refused a mulligan table, a land outcome, Magic's pilot, a list \
         with no hero, and a game the engine does not play."
    );
}
