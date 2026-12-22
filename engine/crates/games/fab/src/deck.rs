//! The deck rules of Flesh and Blood's formats, as the format documents in
//! `curation/formats/fab/` state them: a hero of the right age, weapons and equipment
//! beside the deck, a number of cards, and the most copies of each card, a card being its
//! name and pitch, and one of a legendary card (8.3.6). Every card's supertypes, both
//! sides' for a split-card, are among the hero's (1.1.3, 9.2.2a); a generic card has none
//! (2.14.1a). A card with a hero's specialization, or with a hero-metatype, is played only
//! by a hero of that moniker (8.3.7, 2.6.6), and a macro is in no deck (1.5.2). Where a format retires Living Legends (9.4), a hero that has become one on the
//! format's leaderboard is refused, and so are its signature weapons under any hero, by
//! the points `curation/living_legend/fab.toml` held when the crate was built.
//!
//! What the catalog decides, the banned and restricted lists, is not here.

use std::collections::BTreeMap;

use riffle_engine::language::{Ability, BackKind, Behaviour, Filter};
use riffle_engine::{Cards, Legality, Problem};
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
    /// Whether a hero that has become a Living Legend on the leaderboard of the format's
    /// heroes, the young or the adult, is refused, with its signature weapons.
    pub retires_legends: bool,
}

/// A hero's Living Legend points on its leaderboard, and the signature weapons retired with
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Legend<'a> {
    /// The hero's name as printed.
    pub hero: &'a str,
    /// Whether the hero is young, its points counting on the Blitz leaderboard; otherwise
    /// they count on Classic Constructed's.
    pub young: bool,
    /// The hero's points.
    pub points: u32,
    /// The hero's signature weapons, by their names as printed.
    pub weapons: &'a [&'a str],
}

impl Legend<'_> {
    /// Whether the hero has the points that make it a Living Legend on its leaderboard.
    pub fn is_living_legend(&self) -> bool {
        self.points >= living_legend(self.young)
    }
}

/// Each hero's Living Legend points, as `curation/living_legend/fab.toml` held them when
/// this crate was built.
pub const LEGENDS: &[Legend<'static>] = include!(concat!(env!("OUT_DIR"), "/legends.rs"));

/// The points that make an adult hero a Living Legend, on the Classic Constructed
/// leaderboard.
pub const LIVING_LEGEND: u32 = 1000;

/// The points that make a young hero a Living Legend, on the Blitz leaderboard.
pub const YOUNG_LIVING_LEGEND: u32 = 500;

/// The points that make a hero of this age a Living Legend.
pub const fn living_legend(young: bool) -> u32 {
    if young {
        YOUNG_LIVING_LEGEND
    } else {
        LIVING_LEGEND
    }
}

/// Classic Constructed, Blitz, Commoner, and Living Legend.
pub const FORMATS: [Format; 4] = [
    Format {
        code: "cc",
        young: false,
        cards: (60, None),
        copies: 3,
        retires_legends: true,
    },
    Format {
        code: "blitz",
        young: true,
        cards: (40, Some(40)),
        copies: 2,
        retires_legends: true,
    },
    Format {
        code: "commoner",
        young: true,
        cards: (40, Some(40)),
        copies: 2,
        retires_legends: false,
    },
    Format {
        code: "ll",
        young: false,
        cards: (60, None),
        copies: 3,
        retires_legends: false,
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

/// Whether a hero's name has this moniker: its words, in order, among the words of the
/// name before any comma, each matched whole and without regard to case (2.7.3, 2.7.5).
/// "Boltyn" is the moniker of Ser Boltyn, Breaker of Dawn, and "Data Doll" of Data Doll
/// MKII.
fn has_moniker(name: &str, moniker: &str) -> bool {
    let words =
        |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_lowercase).collect() };
    let personal = words(name.split(',').next().unwrap_or_default());
    let wanted = words(moniker);
    !wanted.is_empty()
        && personal
            .windows(wanted.len())
            .any(|window| window == wanted)
}

/// What the deck rules of the format with this code say of a deck's cards. A deck with no
/// hero has an invalid one.
pub fn legality(code: &str, cards: &Cards) -> Legality {
    let Some(format) = format(code) else {
        return Legality::FormatUnknown(FORMATS.iter().map(|format| format.code).collect());
    };
    let deck = Deck {
        hero: cards.hero.clone().unwrap_or_default(),
        arena: cards.beside.clone(),
        cards: cards.main.clone(),
    };
    let found = problems(format, &deck, LEGENDS);
    if found.is_empty() {
        Legality::Legal
    } else {
        Legality::Illegal(found)
    }
}

/// Every way a deck breaks a format's rules, each as a problem with a stable code, given
/// each hero's Living Legend points.
pub fn problems(format: &Format, deck: &Deck, legends: &[Legend]) -> Vec<Problem> {
    let mut found = Vec::new();
    let hero = &deck.hero;
    let young = hero.subtypes.iter().any(|subtype| subtype == "young");
    if !has(hero, "hero") || young != format.young {
        found.push(Problem::new(
            "fab.hero_invalid",
            &[("card", json!(hero.name)), ("young", json!(format.young))],
        ));
    }
    let retired: Vec<&Legend> = (legends.iter())
        .filter(|legend| {
            format.retires_legends && legend.young == format.young && legend.is_living_legend()
        })
        .collect();
    if let Some(legend) = retired.iter().find(|legend| legend.hero == hero.name) {
        found.push(Problem::new(
            "fab.hero_living_legend",
            &[("card", json!(hero.name)), ("points", json!(legend.points))],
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
        let signed = |legend: &&&Legend| legend.weapons.contains(&card.name.as_str());
        if let Some(legend) = retired.iter().find(signed) {
            found.push(Problem::new(
                "fab.signature_weapon",
                &[("card", json!(card.name)), ("hero", json!(legend.hero))],
            ));
        }
    }
    for card in &deck.cards {
        if has(card, "weapon") || has(card, "equipment") || has(card, "hero") {
            found.push(Problem::new(
                "fab.arena_in_deck",
                &[("card", json!(card.name))],
            ));
        }
        if has(card, "macro") {
            found.push(Problem::new(
                "fab.macro_in_deck",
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
        let heroes = keywords(card, "specialization").filter_map(|filter| filter?.name.as_deref());
        for named in heroes {
            if !has_moniker(&hero.name, named) {
                found.push(Problem::new(
                    "fab.not_specialized",
                    &[("card", json!(card.name)), ("hero", json!(named))],
                ));
            }
        }
        for metatype in &card.metatypes {
            if !has_moniker(&hero.name, metatype.as_str()) {
                found.push(Problem::new(
                    "fab.not_metatype",
                    &[("card", json!(card.name)), ("hero", json!(metatype))],
                ));
            }
        }
        let split = card
            .back
            .as_ref()
            .filter(|_| card.back_kind == BackKind::Split);
        let sides = std::iter::once(&**card).chain(split.map(|back| &**back));
        let foreign = sides
            .flat_map(|side| &side.supertypes)
            .find(|word| !hero.supertypes.contains(word));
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
