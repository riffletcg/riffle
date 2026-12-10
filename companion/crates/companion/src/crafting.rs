//! What is left to craft for the lists a person wants, in the client's own currency.
//!
//! A person puts each list they want in the companion's folder, under `wanted/` and the
//! client's name, as the text the client exports a deck as: a line per card, such as
//! `4 Name (SET) 123`, under headings such as `Deck` and `Sideboard`. Each card is found in
//! the catalog by its name, and counted against the collection the client last wrote, any
//! printing of a card counting toward it. What is missing is counted by rarity, the way
//! the client crafts, against what its counters say the person holds to craft with.

use std::collections::BTreeMap;

use riffle_core_api::{CardCount, Counter};
use serde::Serialize;

use crate::catalog::{Catalog, Named, Rarity, named};
use crate::clients::Client;

/// The rarities a card is crafted at, and none is needed for a basic land.
const CRAFTED: [Rarity; 4] = [
    Rarity::Common,
    Rarity::Uncommon,
    Rarity::Rare,
    Rarity::Mythic,
];

/// The cards a list names, each with the copies it wants, from the text a client exports.
/// A line that is not a count and a name, such as a heading, names no card.
pub fn read_list(text: &str) -> BTreeMap<String, u32> {
    let mut wanted = BTreeMap::new();
    for line in text.lines() {
        if let Some((copies, name)) = card_line(line) {
            *wanted.entry(name.to_owned()).or_default() += copies;
        }
    }
    wanted
}

/// A line such as `4 Name (SET) 123`, `4 Name (SET)`, `4x Name`, or `4 Name`.
fn card_line(line: &str) -> Option<(u32, &str)> {
    let (copies, rest) = line.trim().split_once(' ')?;
    let copies = copies.strip_suffix('x').unwrap_or(copies).parse().ok()?;
    let name = match rest.rfind(" (") {
        Some(at) if rest[at..].contains(')') => &rest[..at],
        _ => rest,
    };
    let name = name.trim();
    (!name.is_empty()).then_some((copies, name))
}

/// Copies of a card a list wants that the person does not hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Missing {
    #[serde(flatten)]
    pub card: Named,
    pub copies: u32,
    /// The rarity it is cheapest to craft at, when the catalog gives one.
    pub rarity: Option<Rarity>,
}

/// One list the person wants, and what it still takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Wanted {
    /// The file's name in the folder.
    pub list: String,
    pub copies: u32,
    pub missing: Vec<Missing>,
    /// The crafts the missing cards take, by rarity.
    pub needs: BTreeMap<Rarity, u32>,
    /// Whether what is held is enough to craft everything missing.
    pub can_finish: bool,
    /// Names the catalog does not have, so that the list cannot be counted whole.
    pub unknown: Vec<String>,
}

/// A card missing from the lists, with how many of them want it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Next {
    #[serde(flatten)]
    pub card: Named,
    pub rarity: Option<Rarity>,
    pub lists: u32,
    /// The most copies any one of them is short of.
    pub copies: u32,
}

/// What the person's wanted lists still take from one client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub client: Client,
    /// What the client's counters say is held to craft with, by rarity, when the client
    /// has written its counters.
    pub held: Option<Held>,
    pub lists: Vec<Wanted>,
    /// The cards missing from the most lists first: the crafts that do the most.
    pub next: Vec<Next>,
}

/// What is held to craft with, by rarity.
pub type Held = BTreeMap<Rarity, i64>;

fn wanted(
    (list, text): (String, String),
    catalog: &Catalog,
    owned: &BTreeMap<u32, u32>,
    held: Option<&Held>,
) -> Wanted {
    let (mut copies, mut missing, mut unknown) = (0, Vec::new(), Vec::new());
    for (name, wants) in read_list(&text) {
        copies += wants;
        let printings = catalog.printings(&name);
        let basic = printings
            .iter()
            .any(|printing| printing.rarity == Some(Rarity::Basic));
        let owns: u32 = printings
            .iter()
            .map(|printing| owned.get(&printing.card).copied().unwrap_or(0))
            .sum();
        match printings.first() {
            None => unknown.push(name),
            Some(first) if !basic && owns < wants => missing.push(Missing {
                card: named(Some(catalog), first.card),
                copies: wants - owns,
                rarity: printings
                    .iter()
                    .filter_map(|printing| printing.rarity)
                    .min(),
            }),
            Some(_) => {}
        }
    }
    let mut needs = BTreeMap::new();
    for short in &missing {
        if let Some(rarity) = short.rarity {
            *needs.entry(rarity).or_default() += short.copies;
        }
    }
    let enough = |(rarity, needs): (&Rarity, &u32)| {
        let held = held.and_then(|held| held.get(rarity));
        held.is_some_and(|held| *held >= i64::from(*needs))
    };
    let priced = missing.iter().all(|short| short.rarity.is_some());
    Wanted {
        list,
        copies,
        can_finish: unknown.is_empty() && priced && needs.iter().all(enough),
        needs,
        missing,
        unknown,
    }
}

/// What a client's wanted lists still take, given the catalog, the latest collection,
/// and the latest counters. Each list is a file's name with the text it holds.
pub fn plan(
    client: Client,
    lists: Vec<(String, String)>,
    catalog: &Catalog,
    owned: &[CardCount],
    counters: Option<&[Counter]>,
) -> Plan {
    let owned: BTreeMap<u32, u32> = owned.iter().map(|held| (held.card, held.count)).collect();
    let held = counters.map(|counters| {
        let count = |rarity: Rarity| {
            let counter = client.wildcard(rarity)?;
            let held = counters.iter().find(|held| held.counter == counter)?;
            Some((rarity, held.value))
        };
        CRAFTED.into_iter().filter_map(count).collect::<Held>()
    });
    let lists: Vec<Wanted> = lists
        .into_iter()
        .map(|list| wanted(list, catalog, &owned, held.as_ref()))
        .collect();

    let mut next: BTreeMap<u32, Next> = BTreeMap::new();
    for short in lists.iter().flat_map(|list| &list.missing) {
        let card = next.entry(short.card.card).or_insert_with(|| Next {
            card: short.card.clone(),
            rarity: short.rarity,
            lists: 0,
            copies: 0,
        });
        card.lists += 1;
        card.copies = card.copies.max(short.copies);
    }
    let mut next: Vec<Next> = next.into_values().collect();
    next.sort_by_key(|card| (std::cmp::Reverse(card.lists), card.rarity, card.card.card));
    Plan {
        client,
        held,
        lists,
        next,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn catalog() -> Catalog {
        let folder = tempfile::tempdir().expect("a folder for the test");
        let path = folder.path().join("arena.json");
        let cards = r#"{"playset": 4, "cards": [
            {"card": 1, "name": "Bear", "set": "ABC", "rarity": "common"},
            {"card": 2, "name": "Bear", "set": "DEF", "rarity": "uncommon"},
            {"card": 3, "name": "Dragon", "set": "ABC", "rarity": "mythic"},
            {"card": 4, "name": "Forest", "set": "ABC", "rarity": "basic"},
            {"card": 5, "name": "Wizard", "set": "ABC", "rarity": "rare"},
            {"card": 6, "name": "Oddity", "set": "ABC"}
        ]}"#;
        fs::write(&path, cards).expect("the catalog is written");
        Catalog::load(&path)
            .expect("it is read")
            .expect("a catalog")
    }

    fn held(card: u32, count: u32) -> CardCount {
        CardCount { card, count }
    }

    fn counter(counter: &str, value: i64) -> Counter {
        Counter {
            counter: counter.to_owned(),
            value,
        }
    }

    #[test]
    fn a_list_is_read_as_the_client_exports_it() {
        let text = "Deck\n4 Bear (ABC) 1\n2x Dragon\n20 Forest (ABC)\n\nSideboard\n1 Bear\n";
        let list = read_list(text);
        let read: Vec<_> = list
            .iter()
            .map(|(name, copies)| (name.as_str(), *copies))
            .collect();
        assert_eq!(read, [("Bear", 5), ("Dragon", 2), ("Forest", 20)]);
        assert!(read_list("Deck\nCompanion\n\n").is_empty());
    }

    #[test]
    fn what_is_missing_is_counted_by_rarity_against_the_wildcards_held() {
        let lists = vec![
            (
                "dragons.txt".to_owned(),
                "4 Bear\n2 Dragon\n24 Forest\n".to_owned(),
            ),
            ("wizards.txt".to_owned(), "1 Dragon\n4 Wizard\n".to_owned()),
        ];
        // One Bear of each printing counts toward the four.
        let owned = [held(1, 1), held(2, 1), held(5, 4)];
        let counters = [
            counter("WildCardCommons", 5),
            counter("WildCardMythics", 1),
            counter("Gems", 100),
        ];
        let plan = plan(Client::Arena, lists, &catalog(), &owned, Some(&counters));

        let held = plan.held.as_ref().expect("the counters were written");
        assert_eq!(held.get(&Rarity::Common), Some(&5));
        assert_eq!(held.get(&Rarity::Rare), None);

        let dragons = &plan.lists[0];
        assert_eq!(dragons.copies, 30);
        let short: Vec<_> = dragons
            .missing
            .iter()
            .map(|missing| (missing.card.card, missing.copies, missing.rarity))
            .collect();
        // The Bear is short two, crafted at its cheapest printing; Forests are free.
        assert_eq!(
            short,
            [(1, 2, Some(Rarity::Common)), (3, 2, Some(Rarity::Mythic))]
        );
        assert!(
            !dragons.can_finish,
            "two mythics take more than one wildcard"
        );

        let wizards = &plan.lists[1];
        assert_eq!(wizards.needs, BTreeMap::from([(Rarity::Mythic, 1)]));
        assert!(wizards.can_finish);

        let next: Vec<_> = plan
            .next
            .iter()
            .map(|card| (card.card.name.as_deref(), card.lists, card.copies))
            .collect();
        assert_eq!(next, [(Some("Dragon"), 2, 2), (Some("Bear"), 1, 2)]);
    }

    #[test]
    fn a_name_the_catalog_lacks_or_a_card_with_no_rarity_keeps_a_list_from_being_finished() {
        let lists = vec![
            ("unknown.txt".to_owned(), "1 Nobody Knows\n".to_owned()),
            ("odd.txt".to_owned(), "1 Oddity\n".to_owned()),
        ];
        let counters = [counter("WildCardCommons", 99)];
        let plan = plan(Client::Arena, lists, &catalog(), &[], Some(&counters));
        assert_eq!(plan.lists[0].unknown, ["Nobody Knows"]);
        assert_eq!(plan.lists[1].missing[0].rarity, None);
        assert!(plan.lists.iter().all(|list| !list.can_finish));

        let unread = super::plan(Client::Arena, Vec::new(), &catalog(), &[], None);
        assert_eq!((unread.held, unread.lists.len()), (None, 0));
    }
}
