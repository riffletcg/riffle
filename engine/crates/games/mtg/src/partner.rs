//! Partner abilities (702.124): which two legendary cards may be one Commander deck's
//! commanders together.
//!
//! A behaviour writes each variant as a keyword: `partner`; `partner with`, whose filter
//! names the other card; a `partner—` keyword with its text, such as
//! `partner—friends forever`; `choose a background`; and `doctor's companion`. The
//! variants never combine (702.124f), and a deck has at most two commanders (702.124g).

use std::sync::Arc;

use riffle_engine::language::{Ability, Behaviour};

/// The most commanders a deck may have (702.124g).
pub const MOST: usize = 2;

/// Whether the cards may be one deck's commanders together: one card always may, and two
/// may when a partner ability of one pairs it with the other.
pub fn together(commanders: &[Arc<Behaviour>]) -> bool {
    match commanders {
        [_] => true,
        [one, other] => pairs(one, other) || pairs(other, one),
        _ => false,
    }
}

/// Whether a partner ability of `one` lets `other` be the second commander.
fn pairs(one: &Behaviour, other: &Behaviour) -> bool {
    let legendary = |card: &Behaviour| card.supertypes.iter().any(|kind| kind == "legendary");
    let has = |card: &Behaviour, word: &str| keywords(card).any(|(keyword, _)| keyword == word);
    let named_partner = |card: &Behaviour, named: &Behaviour| {
        keywords(card).any(|(keyword, partner)| {
            keyword == "partner with" && partner == Some(named.name.as_str())
        })
    };
    let is = |card: &Behaviour, kind: &str| card.types.iter().any(|held| held == kind);
    let background =
        is(other, "enchantment") && other.subtypes.iter().any(|kind| kind == "background");
    // A Time Lord Doctor with no other creature types (702.124m).
    let doctor = is(other, "creature") && {
        let mut kinds: Vec<&str> = other.subtypes.iter().map(|kind| kind.as_str()).collect();
        kinds.sort_unstable();
        kinds == ["doctor", "time lord"]
    };
    legendary(one)
        && legendary(other)
        && ((has(one, "partner") && has(other, "partner"))
            || (named_partner(one, other) && named_partner(other, one))
            || texts(one).iter().any(|text| texts(other).contains(text))
            || (has(one, "choose a background") && background)
            || (has(one, "doctor's companion") && doctor))
}

/// A card's `partner—` keywords, each with its text.
fn texts(card: &Behaviour) -> Vec<&str> {
    (keywords(card).map(|(keyword, _)| keyword))
        .filter(|keyword| keyword.starts_with("partner—"))
        .collect()
}

/// A card's keywords, each with the name its filter gives, if any.
fn keywords(card: &Behaviour) -> impl Iterator<Item = (&str, Option<&str>)> {
    card.abilities
        .iter()
        .filter_map(|ability| match &**ability {
            Ability::Keyword {
                keyword, filter, ..
            } => Some((
                keyword.as_str(),
                filter.as_ref().and_then(|filter| filter.name.as_deref()),
            )),
            _ => None,
        })
}
