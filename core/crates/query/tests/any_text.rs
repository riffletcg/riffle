//! Whatever is typed into a search box, the parser answers: an expression or errors that
//! point inside the text. An expression answers any row, and answers a row folded once as
//! it answers the row.

use std::collections::HashMap;

use proptest::prelude::*;
use riffle_core_api::{Row, Value};
use riffle_core_query::{FoldedRow, fields::GAMES, parse};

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

/// A search of a few terms, each naming a field and one of the words rows hold.
fn search_of_terms() -> impl Strategy<Value = String> {
    let term = "-?(t|o|n|c|id|r|f|set|date|mv)(:|=|!=|>=|<)(creature|draw|bolt|g|green|rare|m|modern|lim-dul's|2024|3)";
    let joined = prop::sample::select(vec![" ", " or "]);
    prop::collection::vec((term, joined), 1..4).prop_map(|terms| {
        terms
            .into_iter()
            .map(|(term, joined)| term + joined)
            .collect()
    })
}

/// Text a row may hold: the words searches name, in other cases, widths, and accents, and
/// anything at all.
fn row_text() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => "(Creature|DRAW|Bolt|G|Green|Rare|M|Modern|legal|2024-01-02|3)( (Draw|creature))?",
        1 => Just("Lim-Dûl’s ＶＡＵＬＴ".to_owned()),
        1 => Just("ＤＲＡＷ  a card".to_owned()),
        1 => any::<String>(),
    ]
}

/// A row with some of the columns searches read, each holding a value of any kind.
fn row() -> impl Strategy<Value = Row> {
    let column = prop::sample::select(vec![
        "name",
        "text",
        "type",
        "colors",
        "color_identity",
        "rarity",
        "mana_value",
        "legalities",
        "date",
        "set",
    ]);
    let value = prop_oneof![
        4 => row_text().prop_map(Value::Text),
        4 => prop::collection::vec(row_text(), 0..3).prop_map(Value::Texts),
        1 => (-3i64..10).prop_map(Value::Integer),
        1 => any::<f64>().prop_map(Value::Number),
        1 => any::<bool>().prop_map(Value::Boolean),
        1 => prop::collection::hash_map(row_text(), row_text(), 0..3).prop_map(Value::Map),
    ];
    prop::collection::vec((column, value), 0..12).prop_map(|fields| Row {
        id: String::new(),
        fields: fields
            .into_iter()
            .map(|(column, value)| (column.to_owned(), value))
            .collect::<HashMap<_, _>>(),
    })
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

    #[test]
    fn a_row_folded_once_answers_a_search_as_the_row_does(
        text in search_of_terms(),
        row in row(),
    ) {
        if let Ok(query) = parse("mtg", &text) {
            let answer = query.matches(&row);
            prop_assert_eq!(query.matches_folded(&FoldedRow::new(row)), answer);
        }
    }
}
