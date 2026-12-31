//! Matchups: every game counted once, the refusal of a policy there is not, the strength
//! of a search and of a tree search, Flesh and Blood's decks against each other, and a
//! four-player Commander pod.

use crate::support::*;

/// The matchup example with other seats and fewer games.
fn matchup(policies: Value, games: u64) -> (Experiment, Inputs) {
    let seat =
        |definition: &mut Value, _: &mut Inputs| definition["run"]["policies"] = policies.clone();
    read_changed("matchup.json", games, &seat).unwrap()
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
    inputs.opponents.clear();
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
fn two_flesh_and_blood_decks_are_played_against_each_other() {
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
    println!("✓ Two Flesh and Blood decks were played against each other in six games.");
}

#[test]
fn a_four_player_commander_pod_counts_every_game_once_for_one_deck_or_none() {
    let (mut experiment, inputs) = example("commander.json");
    experiment.games = 8;
    let results = run(&experiment, &inputs, THREADS).expect("the pod plays");
    let count = |statistic, subject| rows(&results, statistic, subject)[0].successes.unwrap();
    let decks = ["list", "opponent 1", "opponent 2", "opponent 3"];
    let won: u64 = decks.iter().map(|deck| count("won", deck)).sum();
    assert_eq!(
        won + count("drawn", "any"),
        8,
        "every game is won by one deck or none"
    );
    let seats = &results.about.seats;
    assert_eq!(seats.len(), 4);
    let lists: std::collections::BTreeSet<_> = seats.iter().map(|seat| &seat.list_sha256).collect();
    assert_eq!(lists.len(), 4, "each seat has its own list");
    println!(
        "✓ A four-player Commander pod, one deck led by two partners, played 8 games, each counted once."
    );
}

#[test]
fn a_pod_is_refused_unless_every_list_names_its_commanders_and_every_list_a_policy() {
    let without = |definition: &mut Value, inputs: &mut Inputs| {
        definition["run"]["opponent"][2] = json!("lists/mono-red.txt");
        inputs.opponents[2] =
            std::fs::read_to_string(contracts().join("examples/lists/mono-red.txt")).unwrap();
    };
    let refused = changed("commander.json", 2, &without).unwrap_err();
    assert_eq!(refused.code, "run.commanders_invalid");
    assert_eq!(
        json!(refused.params),
        json!({"list": "opponent", "commanders": 0})
    );

    let fewer = |definition: &mut Value, _: &mut Inputs| {
        definition["run"]["policies"].as_array_mut().unwrap().pop();
    };
    let refused = changed("commander.json", 2, &fewer).unwrap_err();
    assert_eq!(refused.code, "definition.seats_invalid");
    assert_eq!(json!(refused.params), json!({"lists": 4, "seats": 3}));
    println!("✓ A pod with a list without a commander, or a list without a policy, is refused.");
}

#[test]
fn a_pod_refuses_two_commanders_that_are_not_partners() {
    let unpaired = |_: &mut Value, inputs: &mut Inputs| {
        let list = &mut inputs.opponents[2];
        *list = list.replace(
            "Commander\n",
            "Commander\n1 Sakashima of a Thousand Faces\n",
        );
    };
    let refused = changed("commander.json", 2, &unpaired).unwrap_err();
    assert_eq!(refused.code, "run.commanders_invalid");
    assert_eq!(
        json!(refused.params),
        json!({"list": "opponent", "commanders": 2})
    );
    println!("✓ A partner beside a legend without partner is refused as a deck's commanders.");
}

/// Three mirror matches of 40 games each at 32 playouts a decision, or of the games and
/// playouts `RIFFLE_STRENGTH_GAMES` and `RIFFLE_STRENGTH_PLAYOUTS` give. On 2026-12-07 the
/// tree search won 42 and the search 38 of 120, with 40 drawn: a small edge, within chance at
/// this many games, so CI leaves it to the weekly run. That run plays more games in parts on
/// several machines: `RIFFLE_STRENGTH_PART` numbers one, which plays games of its own and
/// leaves the verdict to `strength.yml`, which adds the parts' wins. Slow in a debug build:
/// run it with `cargo test --release -p riffle-engine-runner --test experiments -- --ignored`.
#[test]
#[ignore = "plays searched games; run in a release build"]
fn a_tree_search_wins_more_games_than_a_search_with_as_many_playouts() {
    let setting = |name: &str| -> Option<u64> {
        let given = std::env::var(name).ok()?;
        Some(given.parse().expect("a strength setting is a whole number"))
    };
    let games = setting("RIFFLE_STRENGTH_GAMES").unwrap_or(40);
    let playouts = setting("RIFFLE_STRENGTH_PLAYOUTS").unwrap_or(32);
    let part = setting("RIFFLE_STRENGTH_PART");
    let (mut ismcts, mut search, mut played) = (0, 0, 0);
    for list in ["red-green", "mono-red", "white-blue"] {
        let mirror = |definition: &mut Value, inputs: &mut Inputs| {
            let path = format!("lists/{list}.txt");
            let text = std::fs::read_to_string(contracts().join("examples").join(&path)).unwrap();
            let seed = definition["seed"].as_u64().unwrap() + part.unwrap_or(0);
            definition["seed"] = json!(seed);
            definition["list"] = json!(path);
            definition["run"]["opponent"] = json!(path);
            definition["run"]["policies"] = json!([
                {"name": "ismcts", "version": "1", "playouts": playouts},
                {"name": "search", "version": "1", "playouts": playouts}
            ]);
            (inputs.list, inputs.opponents) = (text.clone(), vec![text]);
        };
        let (experiment, inputs) = read_changed("matchup.json", games, &mirror).unwrap();
        let threads = std::thread::available_parallelism().map_or(THREADS, usize::from);
        let results = run(&experiment, &inputs, threads).expect("the mirror match plays");
        let count = |subject| rows(&results, "won", subject)[0].successes.unwrap();
        (ismcts, search, played) = (
            ismcts + count("list"),
            search + count("opponent"),
            played + games,
        );
    }
    println!(
        "A tree search won {ismcts} and a search {search} of {played} mirror games at {playouts} playouts a decision."
    );
    assert!(part.is_some() || ismcts > search);
}
