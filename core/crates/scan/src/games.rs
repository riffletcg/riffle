//! What each game prints that a person chooses from when saving a copy by hand.

use riffle_core_api::{Code, Condition, PrintingChoices, Problem, Stamp};

/// The finishes and editions of a game the scanner saves, the usual finish and `none` first,
/// and whether its cards print a card id. The finishes are named as `collection.csv` writes
/// them, so Magic's non-foil is `normal` like every other game's.
pub(crate) fn printed(
    game: &str,
) -> Option<(bool, &'static [&'static str], &'static [&'static str])> {
    match game {
        "fab" => Some((
            true,
            &["normal", "rainbow-foil", "cold-foil"],
            &["none", "alpha", "first", "unlimited"],
        )),
        "mtg" => Some((false, &["normal", "foil", "etched"], &[])),
        _ => None,
    }
}

/// What a person chooses from when saving a copy of a game's card by hand: whether it
/// prints a card id, its finishes and editions, and the conditions.
pub fn choices(game: &str) -> PrintingChoices {
    let owned = |list: &[&str]| list.iter().map(|each| (*each).to_owned()).collect();
    match printed(game) {
        Some((prints_card_id, finishes, editions)) => PrintingChoices {
            stamp: Stamp::default(),
            prints_card_id,
            finishes: owned(finishes),
            editions: owned(editions),
            conditions: Condition::ALL.to_vec(),
            problems: Vec::new(),
        },
        None => PrintingChoices {
            problems: vec![Problem::new(
                Code::ScanUnknownGame,
                "",
                &[("game", game.into())],
            )],
            ..PrintingChoices::default()
        },
    }
}
