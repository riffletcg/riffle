//! What each fuzz target checks, apart from libFuzzer, so that `cargo test` replays the
//! committed corpus on a stable toolchain and the fuzzers check the same things.
//!
//! Every target takes text, and bytes that are not UTF-8 are read as empty text: each
//! input the engine reads arrives as text.

#![forbid(unsafe_code)]

use riffle_engine::environment::{self, State};
use riffle_engine::language;
use riffle_engine::mana::{Mana, ManaCost};
use riffle_engine_parser::Card;

/// The turns a fuzzed game lasts at most.
const TURNS: u32 = 8;
/// The largest number a fuzzed seat's policy is given, such as a search's playouts.
const PARAMETER: u64 = 2;

/// Read a behaviour document: reading must answer, and a document it accepts must be
/// accepted again, unchanged, once written out.
pub fn behaviour_document(data: &[u8]) {
    if let Ok(document) = language::read(text(data)) {
        let written = serde_json::to_string(&document).expect("a read document is JSON");
        let again = language::read(&written).expect("a written document reads again");
        assert_eq!(again, document);
    }
}

/// Step a game: the action's number on the first line, and the state's JSON after it. The
/// step must give an observation or a problem, and an observation's state must survive
/// its own JSON, as a client sends it back.
///
/// A table over [`TURNS`], or a policy given a number over [`PARAMETER`], is passed over:
/// it plays no differently and only takes longer.
pub fn environment_state(data: &[u8]) {
    let Some((action, state)) = text(data).split_once('\n') else {
        return;
    };
    let (Ok(action), Ok(state)) = (action.parse(), serde_json::from_str::<State>(state)) else {
        return;
    };
    if playable(&state) {
        // A game the engine does not play is stepped as the first it does, which refuses it.
        let played =
            riffle_engine_runner::played(&state.game).unwrap_or(*riffle_engine_runner::GAMES[0]);
        if let Ok(observed) = environment::step(played, state, action) {
            serde_json::to_string(&observed).expect("an observation is JSON");
            let written = serde_json::to_string(&observed.state).expect("a state is JSON");
            let again: State = serde_json::from_str(&written).expect("a written state reads");
            assert_eq!(again, observed.state);
        }
    }
}

/// Read a mana cost and mana to add: reading must answer, and a cost it accepts must give
/// its value, each way of paying it for no more than that value, and itself less itself.
pub fn mana_cost(data: &[u8]) {
    let text = text(data);
    if let Ok(made) = Mana::parse(text) {
        made.total();
    }
    if let Ok(cost) = ManaCost::parse(text) {
        let value = cost.value();
        cost.colours();
        for way in cost.ways() {
            let (settled, _life) = cost.settled(0, &way);
            assert!(settled.either.is_empty() && settled.x == 0);
            assert!(
                settled.value() <= value,
                "{text} settled {way:?} costs more"
            );
        }
        let none = cost.plus(&cost).less(&cost).less(&cost);
        assert_eq!((none.generic, none.named), (0, Mana::default()));
    }
}

/// Read a card's rules text: its name, mana cost, type line, power, toughness, and loyalty
/// on a line each, an empty line for a value it lacks, and its rules text after them. The
/// parser must answer, and a behaviour it writes must read.
pub fn rules_text(data: &[u8]) {
    let mut lines = text(data).splitn(7, '\n');
    let mut next = || {
        lines
            .next()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
    };
    let card = Card {
        name: next().unwrap_or_default(),
        mana_cost: next(),
        type_line: next().unwrap_or_default(),
        power: next(),
        toughness: next(),
        loyalty: next(),
        oracle_text: next(),
    };
    if let Ok(document) = riffle_engine_parser::parse(&card, "fuzzed") {
        let written = serde_json::to_string(&document).expect("a parsed document is JSON");
        language::read(&written).expect("a parsed behaviour reads");
    }
}

/// The input as text, or nothing when it is not UTF-8.
fn text(data: &[u8]) -> &str {
    std::str::from_utf8(data).unwrap_or_default()
}

/// Whether a state's table is quick enough to play.
fn playable(state: &State) -> bool {
    let table = &state.table;
    let modest =
        |value: &serde_json::Value| value.as_u64().is_none_or(|number| number <= PARAMETER);
    let small = |seat: &environment::Seat| seat.plays.params.values().all(modest);
    table.turns <= TURNS && table.seats.iter().all(small)
}
