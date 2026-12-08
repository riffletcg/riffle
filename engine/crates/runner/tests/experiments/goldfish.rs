//! Goldfish games: answers worked by hand and from exact chances, the refusals of what
//! cannot be trusted, and Flesh and Blood's deck with its hero and arena.

use std::fs;

use crate::support::*;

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
fn a_pilot_given_no_keep_table_keeps_by_its_default_one_and_an_empty_one_keeps_every_hand() {
    let list = fs::read_to_string(contracts().join("examples/lists/red-green.txt")).unwrap();
    let outcomes = json!([{"lands": 2}]);
    let played = |keep: Value| {
        let (experiment, inputs) = goldfish(&list, keep, outcomes.clone(), 3, 200);
        run(&experiment, &inputs, THREADS)
            .expect("the games run")
            .rows
    };
    let by_default = played(Value::Null);
    assert_eq!(by_default, played(json!([[2, 5], [2, 5], [1, 5]])));
    let every = played(json!([]));
    let looks = |rows: &[Row]| {
        (rows.iter())
            .filter(|row| row.statistic == "kept_by_look")
            .count()
    };
    assert_eq!((looks(&by_default), looks(&every)), (4, 1));
    println!(
        "✓ A pilot given no keep table keeps by its default one; an empty table keeps every hand."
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
    let expected = json!({"required_status": "tested", "partial": true, "items_below": [{"item_id": "lightning-bolt", "status": "executes"}], "lowest_status": "executes"});
    assert_eq!(coverage, expected, "a partial run says what it ran with");
    let whole = quick(&|_, _| ()).unwrap().about.coverage.lowest_status;
    assert_eq!(serde_json::to_value(whole).unwrap(), "tested");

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

    let sideboard = quick(&|_, inputs| inputs.list = "Sideboard\n2 Mountain\n".to_owned())
        .expect_err("a list with no main deck is refused");
    assert_eq!(sideboard.code, "run.list_empty");
}

#[test]
fn a_catalog_is_named_in_full_or_by_the_digest_of_its_text() {
    let named = |fields: Value| {
        changed("goldfish.json", 20, &|_, inputs| {
            let mut catalog: Value = serde_json::from_str(&inputs.catalog).unwrap();
            for (field, value) in fields.as_object().unwrap() {
                catalog[field] = value.clone();
            }
            inputs.catalog = catalog.to_string();
        })
    };
    let half = named(json!({"manifest_sha256": "c".repeat(64)})).unwrap_err();
    assert_eq!(
        half.to_string(),
        r#"run.catalog_invalid missing=["dataset","version"]"#
    );
    let unread = changed("goldfish.json", 20, &|_, inputs| {
        inputs.catalog = "{".to_owned()
    });
    assert_eq!(unread.unwrap_err().code, "run.catalog_invalid");
    let other = named(
        json!({"dataset": "catalog", "version": "fixture.3", "manifest_sha256": "c".repeat(64)}),
    );
    assert_eq!(other.unwrap_err().code, "run.catalog_mismatch");
    println!(
        "✓ A catalog that names its release in part, or that cannot be read, is refused, and so is \
         one that names another release than the definition's."
    );
}

#[test]
fn a_flesh_and_blood_deck_is_played_out_with_its_hero_and_arena() {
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
    println!("✓ A Flesh and Blood deck was played out alone with its hero, weapon, and equipment.");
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
    assert_eq!(
        refused(&|d, _| d["format"] = json!("upf")),
        r#"run.format_unknown format="upf" formats=["cc","blitz","commoner","ll"]"#
    );
    let blitz = refused(&|d, _| d["format"] = json!("blitz"));
    assert!(
        blitz.starts_with(r#"run.deck_illegal format="blitz" list="list""#)
            && blitz.contains(r#""code":"fab.copies""#),
        "four copies of a card are two too many in Blitz: {blitz}"
    );
    println!(
        "✓ A Flesh and Blood run is refused a mulligan table, a land outcome, Magic's pilot, a list \
         with no hero, a game the engine does not play, a format it does not know, and a deck its \
         format does not allow."
    );
}

#[test]
fn a_lists_sideboard_is_dealt_outside_the_game_and_needs_behaviours_too() {
    let sideboard = |inputs: &mut Inputs| inputs.list.push_str("\nSideboard\n2 Lesson Card\n");
    let results =
        changed("goldfish.json", 50, &|_, inputs| sideboard(inputs)).expect("the games run");
    let seat = &results.about.seats[0];
    assert_eq!((seat.cards, seat.sideboard), (60, 2));

    let missing = changed("goldfish.json", 50, &|_, inputs| {
        sideboard(inputs);
        let behaviours = inputs.behaviours.as_mut().unwrap();
        behaviours.documents.remove("lesson-card.json");
        let mut manifest: Value = serde_json::from_str(&behaviours.manifest).unwrap();
        manifest["items"]
            .as_object_mut()
            .unwrap()
            .remove("lesson-card");
        behaviours.manifest = manifest.to_string();
    })
    .expect_err("a card in the sideboard with no behaviour cannot be dealt");
    assert_eq!(missing.code, "run.items_without_behaviour");
    assert_eq!(
        missing.params["items"],
        json!([{"item_id": "lesson-card", "status": null}])
    );
    println!(
        "✓ A list's sideboard is dealt outside the game and named in the record, and a card in it \
         with no behaviour is refused."
    );
}
