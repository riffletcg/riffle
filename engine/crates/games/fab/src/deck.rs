//! The deck rules of Flesh and Blood's formats, as the format documents in
//! `curation/formats/fab/` state them: a hero of the right age, weapons and equipment
//! beside the deck, a number of cards, and the most copies of each card, a card being its
//! name and pitch, and one of a legendary card (8.3.6). Every card is of the hero's classes
//! and talents, or generic, and a card with a hero's specialization is played only by that
//! hero (8.3.7).
//!
//! What the catalog decides, the banned and restricted lists, is not here.

use std::collections::BTreeMap;

use riffle_engine::Problem;
use riffle_engine::language::{Ability, Behaviour, Filter};
use serde_json::json;

use crate::Deck;

/// One format's deck rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// The format's code, as its document names it.
    pub code: &'static str,
    /// Whether the hero must be young; otherwise it must be an adult, not young.
    pub young: bool,
    /// The fewest cards in the deck, and the most when there is a most.
    pub cards: (usize, Option<usize>),
    /// The most copies of one card.
    pub copies: u32,
}

/// Classic Constructed, Blitz, Commoner, and Living Legend.
pub const FORMATS: [Format; 4] = [
    Format {
        code: "cc",
        young: false,
        cards: (60, None),
        copies: 3,
    },
    Format {
        code: "blitz",
        young: true,
        cards: (40, Some(40)),
        copies: 2,
    },
    Format {
        code: "commoner",
        young: true,
        cards: (40, Some(40)),
        copies: 2,
    },
    Format {
        code: "ll",
        young: false,
        cards: (60, None),
        copies: 3,
    },
];

/// The format with this code.
pub fn format(code: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|format| format.code == code)
}

fn has(card: &Behaviour, kind: &str) -> bool {
    card.types.iter().any(|held| held == kind)
}

/// The keyword abilities of this word a card has, each with the quality it names.
fn keywords<'a>(card: &'a Behaviour, word: &'a str) -> impl Iterator<Item = Option<&'a Filter>> {
    card.abilities
        .iter()
        .filter_map(move |ability| match &**ability {
            Ability::Keyword {
                keyword, filter, ..
            } if keyword == word => Some(filter.as_ref()),
            _ => None,
        })
}

/// Every way a deck breaks a format's rules, each as a problem with a stable code.
pub fn problems(format: &Format, deck: &Deck) -> Vec<Problem> {
    let mut found = Vec::new();
    let hero = &deck.hero;
    let young = hero.subtypes.iter().any(|subtype| subtype == "young");
    if !has(hero, "hero") || young != format.young {
        found.push(Problem::new(
            "fab.hero_invalid",
            &[("card", json!(hero.name)), ("young", json!(format.young))],
        ));
    }
    let count = deck.cards.len();
    let (fewest, most) = format.cards;
    if count < fewest || most.is_some_and(|most| count > most) {
        found.push(Problem::new(
            "fab.deck_size",
            &[
                ("count", json!(count)),
                ("fewest", json!(fewest)),
                ("most", json!(most)),
            ],
        ));
    }
    for card in &deck.arena {
        if !(has(card, "weapon") || has(card, "equipment")) {
            found.push(Problem::new("fab.not_arena", &[("card", json!(card.name))]));
        }
    }
    for card in &deck.cards {
        if has(card, "weapon") || has(card, "equipment") || has(card, "hero") {
            found.push(Problem::new(
                "fab.arena_in_deck",
                &[("card", json!(card.name))],
            ));
        }
    }
    let mut copies: BTreeMap<(&str, Option<u32>), (u32, u32)> = BTreeMap::new();
    for card in deck.arena.iter().chain(&deck.cards) {
        let most = if keywords(card, "legendary").next().is_some() {
            1
        } else {
            format.copies
        };
        let held = copies.entry((card.name.as_str(), card.pitch)).or_default();
        *held = (held.0 + 1, most);
        // A specialization names the hero by the start of its name, as "Aria" names Aria,
        // Edge of Dawn.
        let heroes = keywords(card, "specialization").filter_map(|filter| filter?.name.as_deref());
        for named in heroes {
            if !hero.name.starts_with(named) {
                found.push(Problem::new(
                    "fab.not_specialized",
                    &[("card", json!(card.name)), ("hero", json!(named))],
                ));
            }
        }
        let foreign = card
            .supertypes
            .iter()
            .find(|word| *word != "generic" && !hero.supertypes.contains(word));
        if let Some(word) = foreign {
            found.push(Problem::new(
                "fab.not_hero_card",
                &[("card", json!(card.name)), ("class", json!(word))],
            ));
        }
    }
    for ((name, pitch), (count, most)) in copies {
        if count > most {
            found.push(Problem::new(
                "fab.copies",
                &[
                    ("card", json!(name)),
                    ("pitch", json!(pitch)),
                    ("count", json!(count)),
                ],
            ));
        }
    }
    found
}
