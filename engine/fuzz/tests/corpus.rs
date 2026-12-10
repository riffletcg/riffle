//! Every input in the committed corpus, through the check its fuzz target makes, so a
//! stable toolchain keeps what the fuzzers found.

use std::fs;
use std::path::Path;

fn replay(target: &str, check: fn(&[u8])) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join(target);
    let mut inputs: Vec<_> = fs::read_dir(&folder)
        .expect("every target has a corpus")
        .map(|entry| entry.unwrap().path())
        .collect();
    inputs.sort();
    assert!(!inputs.is_empty(), "{target}'s corpus is empty");
    for input in inputs {
        // Shown only when a check fails, to name the input that failed it.
        println!("{}", input.display());
        check(&fs::read(&input).unwrap());
    }
}

#[test]
fn behaviour_document() {
    replay("behaviour_document", riffle_engine_fuzz::behaviour_document);
}

#[test]
fn environment_state() {
    replay("environment_state", riffle_engine_fuzz::environment_state);
}

#[test]
fn mana_cost() {
    replay("mana_cost", riffle_engine_fuzz::mana_cost);
}

#[test]
fn rules_text() {
    replay("rules_text", riffle_engine_fuzz::rules_text);
}
