//! Whatever is typed into a search box, the parser answers: an expression or errors that
//! point inside the text.

use proptest::prelude::*;
use riffle_core_api::Row;
use riffle_core_query::{fields::GAMES, parse};

/// Text made of the pieces searches are made of, so that deep and odd shapes turn up far
/// more often than they would among random characters.
fn search_text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just("(".to_owned()),
        Just(")".to_owned()),
        Just("-".to_owned()),
        Just("\"".to_owned()),
        Just(" or ".to_owned()),
        Just(" and ".to_owned()),
        Just(" ".to_owned()),
        "(t|c|id|mv|f|usd|date|r|pitch|nope)(:|=|!=|<|<=|>|>=)",
        "[a-z0-9@.-]{0,6}",
        any::<char>().prop_map(String::from),
    ];
    prop::collection::vec(piece, 0..24).prop_map(|pieces| pieces.concat())
}

proptest! {
    #[test]
    fn any_text_gives_an_expression_or_errors_inside_the_text(
        game in prop::sample::select(GAMES),
        text in search_text(),
    ) {
        let length = u32::try_from(text.chars().count()).unwrap();
        let empty = Row { id: String::new(), fields: Default::default() };
        match parse(game, &text) {
            // An expression can always be evaluated, even on a row with no fields.
            Ok(query) => { query.matches(&empty); }
            Err(errors) => {
                prop_assert!(!errors.is_empty());
                for error in errors {
                    prop_assert!(error.span.start <= error.span.end && error.span.end <= length);
                }
            }
        }
    }
}
