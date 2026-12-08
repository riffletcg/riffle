//! Opening hands and draws: estimates beside their exact values.

use crate::support::*;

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

#[test]
fn a_definition_that_leaves_out_the_hand_and_turns_takes_the_game_s_own_hand() {
    let given = changed("draws.json", 2_000, &|_, _| ()).expect("the example runs");
    let left_out = changed("draws.json", 2_000, &|definition, _| {
        drop(definition["run"].as_object_mut().unwrap().remove("hand"));
    })
    .expect("a Magic hand is seven cards");
    assert_eq!(given.rows, left_out.rows, "the example's hand is seven");

    let opening = changed("draws.json", 2_000, &|definition, _| {
        drop(definition["run"].as_object_mut().unwrap().remove("turns"));
    })
    .expect("a run of the opening hand alone");
    assert!(
        opening
            .rows
            .iter()
            .all(|row| row.statistic != "seen_by_turn")
    );
    assert!(rows(&opening, "opening_hand", "lands").len() == 8);
    println!(
        "✓ A Magic hand left out is seven cards, and turns left out look at the opening hand."
    );
}

#[test]
fn a_flesh_and_blood_hand_is_its_hero_s_intellect_and_counts_each_pitch() {
    let results = changed("fab-draws.json", 100_000, &|_, _| ()).expect("the example runs");
    let checks = &results.about.exact_checks;
    assert!(checks.passed && checks.checked > 0, "{checks:?}");
    for pitch in ["red", "yellow", "blue"] {
        let counts = rows(&results, "opening_hand", pitch);
        assert_eq!(counts.len(), 5, "Brisk Recruit's intellect is four");
        assert!(counts.iter().all(|row| row.exact_value.is_some()));
    }
    let behaviours = results.about.releases.behaviours.as_ref();
    assert!(
        behaviours.is_some(),
        "the release the intellect was read from is named"
    );
    assert_eq!(
        results.about.seats[0].cards, 40,
        "the hero and arena are not drawn"
    );

    let given = changed("fab-draws.json", 1_000, &|definition, inputs| {
        definition["run"]["hand"] = json!(6);
        definition["releases"]
            .as_object_mut()
            .unwrap()
            .remove("behaviours");
        inputs.behaviours = None;
    })
    .expect("a hand given needs no behaviours");
    assert_eq!(rows(&given, "opening_hand", "red").len(), 7);

    let refused = |change: Change| {
        changed("fab-draws.json", 10, change)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        refused(&|definition, _| definition["run"]["turns"] = json!(3)),
        r#"run.turns_unsupported game="fab" turns=3"#
    );
    let looks =
        json!({"group": "red", "looks": [{"cards": 4, "keep_at_least": 0, "keep_at_most": 4}]});
    assert_eq!(
        refused(&|definition, _| definition["run"]["mulligan"] = looks.clone()),
        r#"run.mulligan_unsupported game="fab""#
    );
    assert_eq!(
        refused(&|_, inputs| inputs.list = inputs.list.replace("Hero: Brisk Recruit\n", "")),
        "run.heroes_invalid heroes=0"
    );
    println!(
        "✓ A Flesh and Blood opening hand of the hero's intellect agrees with its exact values for \
         each pitch, and turns, a mulligan, and a list with no hero are refused."
    );
}
