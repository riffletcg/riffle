//! Sealed pools and drafts: exact values, seats and their policies, and the refusals of a
//! recipe that cannot be read or dealt.

use std::fs;

use crate::support::*;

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
    let runs: [(&str, Change); 3] = [
        ("sealed.json", &|_, _| ()),
        ("draft.json", &random_seats),
        ("rochester.json", &random_seats),
    ];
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
fn a_rochester_and_a_winston_draft_each_deal_every_pod_the_same_way_for_a_seed() {
    let games = 4_000;
    let chosen = |results: &Results, group: &str, count: u32| {
        let pools = rows(results, "pool_at_least", group).into_iter();
        let asked = pools.filter(|row| row.count == Some(count));
        values(&asked.collect::<Vec<_>>())
    };
    // The seat that rates the red cards, and the seat that wants creatures, each holds
    // more of them than any seat that picks at random.
    let examples = [
        ("rochester.json", "red", 2),
        ("winston.json", "creatures", 6),
    ];
    for (name, group, count) in examples {
        let results = changed(name, games, &|_, _| ()).expect("the pods are dealt");
        let again = changed(name, games, &|_, _| ()).expect("the pods are dealt again");
        let other = changed(name, games, &|definition, _| definition["seed"] = json!(1))
            .expect("the pods are dealt under another seed");
        assert!(results.rows == again.rows, "{name} differs from itself");
        assert!(
            results.rows != other.rows,
            "{name} is the same under another seed"
        );
        for row in &results.rows {
            assert_eq!(
                row.exact_value.is_some(),
                row.statistic == "pack_exactly",
                "{name}: {}",
                row.sentence()
            );
        }
        assert!(results.about.exact_checks.passed, "{name}");
        let held = chosen(&results, group, count);
        let (chooser, others) = held.split_last().expect("the pod has seats");
        assert!(
            others.iter().all(|share| share < chooser),
            "{name}: {held:?}"
        );
        println!(
            "✓ {name}: every pod is dealt the same way twice under one seed and otherwise under another, and the seat that chooses holds at least {count} {group} in a share {:.2} of pods against at most {:.2} for the others.",
            chooser.unwrap_or_default(),
            others
                .iter()
                .flatten()
                .fold(0.0_f64, |most, share| most.max(*share))
        );
    }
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

    let rochester = changed("rochester.json", 100, &|_, _| ()).expect("the example runs");
    let rated = &rochester.about.seats[3].policy;
    let rated = serde_json::to_value(rated).expect("a policy is JSON");
    assert_eq!(
        (&rated["name"], &rated["ratings"]["lightning-bolt"]),
        (&json!("ratings"), &json!(0.9))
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
    let refusals: [(&str, &str, Change, &str); 14] = [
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
            r#"draft.item_on_two_sheets item_id="plains" sheets=["cube","lands"]"#,
        ),
        (
            "a sheet that lists a card the cube lacks",
            "sealed.json",
            &stray,
            r#"draft.item_outside_cube item_id="black-lotus" sheet="cube""#,
        ),
        (
            "two sheets of one name",
            "sealed.json",
            &twice,
            r#"draft.sheet_twice sheet="cube""#,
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
            r#"draft.sheet_unknown sheet="rares""#,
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
            r#"draft.item_outside_cube item_id="black-lotus""#,
        ),
        (
            "a policy there is not",
            "draft.json",
            &|definition, _| definition["run"]["pod"]["policies"][0]["name"] = json!("rare-first"),
            r#"run.policy_unknown name="rare-first""#,
        ),
        (
            "a rating for a card the cube lacks",
            "rochester.json",
            &|definition, _| {
                definition["run"]["pod"]["policies"][3]["ratings"]["black-lotus"] = json!(1.0)
            },
            r#"draft.item_outside_cube item_id="black-lotus""#,
        ),
        (
            "ratings given to a policy that takes none",
            "rochester.json",
            &|definition, _| {
                definition["run"]["pod"]["policies"][3]["name"] = json!("first-of-groups")
            },
            r#"run.policy_takes_no_ratings name="first-of-groups""#,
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
