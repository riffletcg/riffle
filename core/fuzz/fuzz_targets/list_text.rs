//! Any bytes as list text, for any game: the parser must answer, and what it read must
//! resolve against an empty release and survive its own JSON.

#![no_main]

use libfuzzer_sys::fuzz_target;
use riffle_core_api::{ListText, from_json, to_json};
use riffle_core_lists::{parse, resolve};
use riffle_core_query::fields::GAMES;

fuzz_target!(|data: &[u8]| {
    let Some((game, text)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(text) else {
        return;
    };
    let list = parse(GAMES[usize::from(*game) % GAMES.len()], text);
    let again: ListText = from_json(&to_json(&list)).expect("a read list is valid JSON");
    assert_eq!(again, list);
    let resolved = resolve(&list, &[], &[], None);
    assert_eq!(resolved.entries.len(), list.entries.len());
});
