//! Any bytes as search text, for any game: the parser must answer with an expression that
//! can be evaluated, or with errors that point inside the text.

#![no_main]

use libfuzzer_sys::fuzz_target;
use riffle_core_api::Row;
use riffle_core_query::{fields::GAMES, parse};

fuzz_target!(|data: &[u8]| {
    let Some((game, text)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(text) else {
        return;
    };
    match parse(GAMES[usize::from(*game) % GAMES.len()], text) {
        Ok(query) => {
            let row = Row {
                id: String::new(),
                fields: Default::default(),
            };
            query.matches(&row);
        }
        Err(errors) => {
            let length = text.chars().count();
            assert!(!errors.is_empty());
            for error in errors {
                assert!(error.span.start <= error.span.end);
                assert!(error.span.end as usize <= length);
            }
        }
    }
});
