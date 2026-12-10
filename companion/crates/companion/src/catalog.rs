//! A catalog file: the name and the set of each of a client's cards.
//!
//! A log names a card by the client's own number for it. With a catalog file beside the
//! companion's data the numbers are shown as names, and the collection is counted against
//! each set. Without one, everything still works and cards are shown by number.
//!
//! The file is JSON: `playset`, the most copies of a card worth owning; `cards`, each with
//! its `card` number, `name`, `set`, and, where it is known, `rarity`; and, when it was
//! made from one, the `release` it came from.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use riffle_core_api::CardCount;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// How rare a printing is, which decides what crafting it costs in a client that crafts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rarity {
    /// A basic land, which clients give without crafting.
    Basic,
    Common,
    Uncommon,
    Rare,
    Mythic,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Card {
    card: u32,
    name: String,
    set: String,
    #[serde(default)]
    rarity: Option<Rarity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    release: Option<String>,
    playset: u32,
    cards: Vec<Card>,
}

/// A client's cards by number.
pub struct Catalog {
    pub release: Option<String>,
    playset: u32,
    cards: BTreeMap<u32, Card>,
    /// Each card's numbers under its name, and under its front face's name where it has
    /// two faces, since a list may name it either way.
    names: BTreeMap<String, Vec<u32>>,
}

/// One printing of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printing {
    pub card: u32,
    pub rarity: Option<Rarity>,
}

/// A card as it is shown: by its name where the catalog has it, and by its number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Named {
    pub card: u32,
    pub name: Option<String>,
}

/// How much of one set a person owns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Completion {
    pub set: String,
    /// The set's cards, and how many of them the person owns at least one copy of.
    pub cards: u32,
    pub owned: u32,
    /// The copies that make a playset of every card, and how many of them the person owns.
    pub copies: u32,
    pub copies_owned: u32,
}

impl Catalog {
    /// Read the catalog file at a path. No file is no catalog.
    pub fn load(path: &Path) -> Result<Option<Self>> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(Error::file(path, error)),
        };
        let file: File = serde_json::from_str(&text).map_err(|error| Error::file(path, error))?;
        let mut names: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for card in &file.cards {
            let front = card.name.split(" // ").next().unwrap_or_default();
            names.entry(card.name.clone()).or_default().push(card.card);
            if front != card.name {
                names.entry(front.to_owned()).or_default().push(card.card);
            }
        }
        Ok(Some(Self {
            release: file.release,
            playset: file.playset,
            cards: file
                .cards
                .into_iter()
                .map(|card| (card.card, card))
                .collect(),
            names,
        }))
    }

    /// Every printing of the card with a name, or with that name on its front face.
    pub fn printings(&self, name: &str) -> Vec<Printing> {
        let numbers = self.names.get(name).map_or(&[][..], Vec::as_slice);
        let printing = |card: &u32| Printing {
            card: *card,
            rarity: self.cards[card].rarity,
        };
        numbers.iter().map(printing).collect()
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// How much of each set a collection holds, in the order of the sets' names.
    pub fn completion(&self, owned: &[CardCount]) -> Vec<Completion> {
        let owned: BTreeMap<u32, u32> = owned.iter().map(|held| (held.card, held.count)).collect();
        let mut sets: BTreeMap<&str, Completion> = BTreeMap::new();
        for card in self.cards.values() {
            let held = owned.get(&card.card).copied().unwrap_or(0);
            let set = sets.entry(&card.set).or_insert_with(|| Completion {
                set: card.set.clone(),
                cards: 0,
                owned: 0,
                copies: 0,
                copies_owned: 0,
            });
            set.cards += 1;
            set.owned += u32::from(held > 0);
            set.copies += self.playset;
            set.copies_owned += held.min(self.playset);
        }
        sets.into_values().collect()
    }
}

/// A card with its name, when there is a catalog and it has the card.
pub fn named(catalog: Option<&Catalog>, card: u32) -> Named {
    let name = catalog.and_then(|catalog| Some(catalog.cards.get(&card)?.name.clone()));
    Named { card, name }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{
        "release": "made-up",
        "playset": 4,
        "cards": [
            {"card": 70001, "name": "First", "set": "ABC"},
            {"card": 70002, "name": "Second", "set": "ABC"},
            {"card": 70003, "name": "Third", "set": "ABC"},
            {"card": 80001, "name": "Other", "set": "XYZ", "rarity": "rare"},
            {"card": 80002, "name": "Other", "set": "XYZ", "rarity": "mythic"},
            {"card": 80003, "name": "Front // Back", "set": "XYZ"}
        ]
    }"#;

    fn catalog() -> Catalog {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let path = folder.path().join("arena.json");
        assert!(
            Catalog::load(&path)
                .expect("no file is no catalog")
                .is_none()
        );
        fs::write(&path, CATALOG).expect("the catalog is written");
        Catalog::load(&path)
            .expect("the catalog is read")
            .expect("a catalog")
    }

    #[test]
    fn a_card_is_named_where_the_catalog_has_it() {
        let catalog = catalog();
        assert_eq!(named(Some(&catalog), 70002).name.as_deref(), Some("Second"));
        assert_eq!(named(Some(&catalog), 99999).name, None);
        assert_eq!(
            named(None, 70002),
            Named {
                card: 70002,
                name: None
            }
        );
    }

    #[test]
    fn a_collection_is_counted_against_each_set_by_card_and_by_playset() {
        let held = |card, count| CardCount { card, count };
        // Six copies count as a playset and no more; a card outside the catalog counts
        // for no set.
        let owned = [held(70001, 6), held(70002, 1), held(12345, 4)];
        let sets = catalog().completion(&owned);
        let counts: Vec<_> = sets
            .iter()
            .map(|set| {
                (
                    set.set.as_str(),
                    set.owned,
                    set.cards,
                    set.copies_owned,
                    set.copies,
                )
            })
            .collect();
        assert_eq!(counts, [("ABC", 2, 3, 5, 12), ("XYZ", 0, 3, 0, 12)]);
    }

    #[test]
    fn a_card_is_found_by_its_name_or_its_front_face_in_every_printing() {
        let catalog = catalog();
        let printings = catalog.printings("Other");
        let rarities: Vec<_> = printings.iter().map(|printing| printing.rarity).collect();
        assert_eq!(rarities, [Some(Rarity::Rare), Some(Rarity::Mythic)]);
        assert_eq!(catalog.printings("Front")[0].card, 80003);
        assert_eq!(catalog.printings("Front // Back")[0].rarity, None);
        assert!(catalog.printings("Back").is_empty());
    }
}
