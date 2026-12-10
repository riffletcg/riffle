//! The learner's environment: each game's observation contract, written from its encoding
//! and fitting its schema, and the native environment, which plays the game the replayed
//! one plays and shows each seat only what it may see.

use std::fs;
use std::path::PathBuf;

use riffle_engine::environment::native::Environment;
use riffle_engine::environment::{self, Encoding, Table};
use riffle_engine_mtg::ENCODING as MTG;
use riffle_engine_runner::{GAMES, played};
use serde_json::{Value, json};

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/observation")
}

fn written(encoding: &Encoding) -> String {
    let contract = serde_json::to_value(encoding.contract()).unwrap();
    serde_json::to_string_pretty(&contract).unwrap() + "\n"
}

/// Run with `RIFFLE_WRITE_CONTRACT=1` to write the files after an encoding has changed.
#[test]
fn each_games_contract_is_the_one_its_encoding_gives_and_fits_the_schema() {
    let schema = fs::read_to_string(contracts().join("observation.schema.json")).unwrap();
    let schema = jsonschema::validator_for(&serde_json::from_str(&schema).unwrap())
        .expect("the schema is a schema");
    for encoding in GAMES.iter().filter_map(|played| played.encoding) {
        let path = contracts().join(format!("{}.json", encoding.game));
        if std::env::var_os("RIFFLE_WRITE_CONTRACT").is_some() {
            fs::write(&path, written(encoding)).unwrap();
        }
        let kept = fs::read_to_string(&path).unwrap();
        assert!(
            kept == written(encoding),
            "{} is not what the encoding gives; run this test with RIFFLE_WRITE_CONTRACT=1 to \
             write it again",
            path.display()
        );
        let contract: Value = serde_json::from_str(&kept).unwrap();
        let wrong: Vec<String> = schema
            .iter_errors(&contract)
            .map(|e| e.to_string())
            .collect();
        assert!(
            wrong.is_empty(),
            "{} does not fit the schema: {wrong:?}",
            path.display()
        );
        let length: u64 = (contract["tables"].as_array().unwrap().iter())
            .map(|table| {
                table["rows"].as_u64().unwrap() * table["columns"].as_array().unwrap().len() as u64
            })
            .sum();
        assert_eq!(
            contract["length"], length,
            "the tables add up to the length"
        );
        let mut spoilt = contract.clone();
        spoilt["tables"].as_array_mut().unwrap().swap(0, 1);
        assert!(!schema.is_valid(&spoilt), "the tables are in their order");
        println!(
            "✓ {} is written from its encoding, fits the schema, and adds up.",
            path.display()
        );
    }
}

/// A Magic duel of 30-card decks of Mountains and Lightning Bolts, the first seat played by
/// a person and the second by `second`.
fn duel(second: &str, turns: u32) -> Table {
    let behaviours = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../behaviours/mtg");
    let document = |item: &str| -> Value {
        let path = behaviours.join(format!("{item}.json"));
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };
    let deck =
        json!([{"item_id": "mountain", "count": 16}, {"item_id": "lightning-bolt", "count": 14}]);
    serde_json::from_value(json!({
        "seats": [
            {"deck": deck, "plays": {"policy": "person"}},
            {"deck": deck, "plays": {"policy": second}},
        ],
        "behaviours": [document("mountain"), document("lightning-bolt")],
        "turns": turns,
    }))
    .unwrap()
}

/// The answer a test gives at its numbered decision: spread over the options offered.
fn answer(number: usize, allowed: usize) -> usize {
    (number * 7 + 3) % allowed
}

#[test]
fn the_native_environment_plays_the_game_the_replayed_one_plays() {
    let magic = played("mtg").unwrap();
    let table = duel("random", 12);
    let mut native = Environment::reset(magic, &MTG, 7, table.clone()).unwrap();
    let mut replayed = environment::reset(magic, 7, table).unwrap();
    let mut decisions = 0;
    while let Some(seat) = native.agent_selection() {
        let asking = replayed.asking.as_ref().expect("both are asked");
        assert_eq!(asking.seat, seat);
        assert_eq!(native.view(seat).unwrap(), replayed.view);
        let mask = native.observe(seat).unwrap().action_mask;
        let allowed = mask.iter().filter(|allowed| **allowed == 1).count();
        assert_eq!(allowed, asking.options.len().min(MTG.actions));
        let action = answer(decisions, allowed);
        native.step(action).unwrap();
        replayed = environment::step(magic, replayed.state.clone(), action).unwrap();
        decisions += 1;
    }
    assert!(replayed.over);
    assert_eq!(
        (native.game().turn, native.game().winner()),
        (replayed.turn, replayed.winner)
    );
    println!(
        "✓ The native and replayed environments played the same game of {decisions} decisions."
    );
}

#[test]
fn a_seat_observes_what_it_sees_and_its_reward_when_the_game_ends() {
    let magic = played("mtg").unwrap();
    let mut native = Environment::reset(magic, &MTG, 3, duel("random", 40)).unwrap();
    let tables = MTG.contract().tables;
    let width = |table: usize| tables[table].columns.len();
    // The first rows of objects are the observing seat's hand, then its other zones, and
    // then the next seat's hand.
    let own = MTG.places.hand + MTG.places.graveyard + MTG.places.pitch + MTG.places.arsenal;
    let objects = width(0) + 4 * width(1);
    let hand = |observation: &[i32], seat: usize| {
        let first = objects + seat * own * width(2);
        observation[first..first + MTG.places.hand * width(2)].to_vec()
    };
    let mut decisions = 0;
    while let Some(seat) = native.agent_selection() {
        let mine = native.observe(seat).unwrap();
        assert_eq!(mine.observation.len(), MTG.length());
        assert!(
            mine.observation[4] >= 0,
            "a seat asked to decide is told what about"
        );
        let held = mine.observation[width(0) + 3];
        assert_eq!(
            hand(&mine.observation, 0)
                .iter()
                .step_by(width(2))
                .filter(|p| **p == 1)
                .count(),
            usize::try_from(held).unwrap()
        );
        assert!(
            hand(&mine.observation, 1).iter().all(|value| *value == 0),
            "another's hand is hidden"
        );
        let theirs = native.observe(1).unwrap();
        assert!(
            theirs.action_mask.iter().all(|allowed| *allowed == 0),
            "a seat not asked may not act"
        );
        assert_eq!(theirs.observation[4], -1);
        assert!(hand(&theirs.observation, 1).iter().all(|value| *value == 0));
        let allowed = mine
            .action_mask
            .iter()
            .filter(|allowed| **allowed == 1)
            .count();
        let refused = native.step(allowed).unwrap_err();
        assert_eq!(refused.code, "engine.action_invalid");
        native.step(answer(decisions, allowed)).unwrap();
        decisions += 1;
    }
    let (rewards, game) = (native.rewards(), native.game());
    let last = native.last(0).unwrap();
    match game.winner() {
        Some(winner) => {
            assert_eq!(rewards[winner], 1);
            assert_eq!(rewards[1 - winner], -1);
            assert!(last.terminated && !last.truncated);
        }
        None => assert!(rewards == [0, 0] && (last.terminated || last.truncated)),
    }
    assert!(
        native.observe(2).is_none() && native.last(2).is_none(),
        "there is no third seat"
    );
    let over = native.step(0).unwrap_err();
    assert_eq!(over.code, "engine.game_over");
    assert_eq!(json!(over.params), json!({"decisions": decisions}));
    println!(
        "✓ Over {decisions} decisions each seat saw its own hand alone, and the game ended with rewards {rewards:?}."
    );
}

#[test]
fn a_table_the_game_cannot_seat_is_refused_and_a_game_dropped_midway_stops() {
    let magic = played("mtg").unwrap();
    let mut table = duel("greedy", 4);
    let refused = Environment::reset(magic, &MTG, 1, table.clone())
        .err()
        .unwrap();
    assert_eq!(refused.code, "engine.setup_invalid");
    table.seats[1].plays.policy = "random".to_owned();
    let fab = played("fab").unwrap();
    let refused = Environment::reset(fab, &MTG, 1, table.clone())
        .err()
        .unwrap();
    assert_eq!(
        refused.code, "engine.setup_invalid",
        "an encoding of another game"
    );
    let begun = Environment::reset(magic, &MTG, 1, table).unwrap();
    assert!(begun.agent_selection().is_some());
    drop(begun);
    println!(
        "✓ A seat with no such policy and another game's encoding are refused, and a game dropped midway ends."
    );
}
