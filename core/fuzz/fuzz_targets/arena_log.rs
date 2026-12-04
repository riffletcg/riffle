//! Any bytes as a Magic: The Gathering Arena log: the reader must answer, count no more
//! unknown messages than the log has lines, and give a result that survives its own JSON.

#![no_main]

use libfuzzer_sys::fuzz_target;
use riffle_core_api::{GameLog, from_json, to_json};
use riffle_core_imports::mtg::arena::parse;

fuzz_target!(|data: &[u8]| {
    let log = parse(data);
    assert!(log.unknown <= log.lines);
    let again: GameLog = from_json(&to_json(&log)).expect("a read log is valid JSON");
    assert_eq!(again, log);
});
