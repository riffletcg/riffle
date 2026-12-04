//! The formats' deck rules: the same as the format documents state, and a deck that breaks
//! one is told which.

use std::path::PathBuf;
use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::library::Library;
use riffle_engine_fab::Deck;
use riffle_engine_fab::deck::{FORMATS, format, problems};

fn library() -> Library {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/fab");
    Library::read(&folder).expect("the behaviours release reads")
}

fn card(library: &Library, item: &str) -> Arc<Behaviour> {
    Arc::clone(
        &library
            .get(item)
            .expect("the card has a behaviour")
            .behaviour,
    )
}

/// A generic action card with a name of its own and a pitch of 1.
fn filler(number: usize) -> Arc<Behaviour> {
    let written = serde_json::json!({
        "name": format!("Card {number}"),
        "supertypes": ["generic"],
        "types": ["action"],
        "pitch": 1,
    });
    Arc::new(serde_json::from_value(written).expect("the card reads"))
}

/// A deck of the hero, a weapon, an equipment, and `count` cards, `copies` copies of each.
fn deck(library: &Library, hero: &str, count: usize, copies: usize) -> Deck {
    let cards = (0..count).map(|place| filler(place / copies)).collect();
    Deck {
        hero: card(library, hero),
        arena: vec![
            card(library, "training-blade"),
            card(library, "plated-gauntlet"),
        ],
        cards,
    }
}

fn codes(format_code: &str, deck: &Deck) -> Vec<&'static str> {
    let format = format(format_code).expect("the format is known");
    problems(format, deck)
        .into_iter()
        .map(|problem| problem.code)
        .collect()
}

#[test]
fn each_format_has_the_rules_its_document_states() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../curation/formats/fab");
    for format in FORMATS {
        let path = folder.join(format!("{}.toml", format.code));
        let text = std::fs::read_to_string(&path).expect("the format document is there");
        let document: toml::Table = toml::from_str(&text).expect("the format document reads");
        let sections = document["sections"].as_array().expect("it has sections");
        let main = sections
            .iter()
            .find(|section| section["name"].as_str() == Some("main"))
            .expect("it has a main section");
        let fewest = main["min"].as_integer().map(|count| count as usize);
        let most = main
            .get("max")
            .and_then(toml::Value::as_integer)
            .map(|count| count as usize);
        let copies = document["limits"].as_array().unwrap()[0]["max"].as_integer();
        let young = text.contains("young hero");
        println!(
            "✓ {}: {fewest:?} to {most:?} cards, {copies:?} copies, a young hero: {young}",
            format.code
        );
        assert_eq!((Some(format.cards.0), format.cards.1), (fewest, most));
        assert_eq!(copies, Some(i64::from(format.copies)));
        assert_eq!(young, format.young, "{}", format.code);
    }
}

#[test]
fn a_legal_deck_has_no_problems_and_a_broken_one_is_told_why() {
    let library = library();
    let classic = deck(&library, "aria-edge-of-dawn", 60, 3);
    let blitz = deck(&library, "brisk-recruit", 40, 2);
    println!("✓ a Classic Constructed deck of 60 cards with an adult hero is legal");
    assert_eq!(codes("cc", &classic), Vec::<&str>::new());
    println!("✓ a Blitz deck of 40 cards with a young hero is legal");
    assert_eq!(codes("blitz", &blitz), Vec::<&str>::new());

    println!("✓ a young hero is not a Classic Constructed hero, nor an adult one a Blitz hero");
    assert_eq!(
        codes("cc", &deck(&library, "brisk-recruit", 60, 3)),
        ["fab.hero_invalid"]
    );
    assert_eq!(
        codes("commoner", &deck(&library, "aria-edge-of-dawn", 40, 2)),
        ["fab.hero_invalid"]
    );

    println!("✓ 59 cards are too few for Classic Constructed, and 41 too many for Blitz");
    assert_eq!(
        codes("cc", &deck(&library, "aria-edge-of-dawn", 59, 3)),
        ["fab.deck_size"]
    );
    assert_eq!(
        codes("blitz", &deck(&library, "brisk-recruit", 41, 2)),
        ["fab.deck_size"]
    );

    println!(
        "✓ three copies of a card are too many for Blitz, the red and the blue being two cards"
    );
    let mut tripled = deck(&library, "brisk-recruit", 40, 2);
    let (red, blue) = (
        card(&library, "ember-strike-red"),
        card(&library, "ember-strike-blue"),
    );
    tripled.cards[..4].clone_from_slice(&[red.clone(), red.clone(), blue.clone(), blue]);
    assert_eq!(codes("blitz", &tripled), Vec::<&str>::new());
    tripled.cards[4] = red;
    assert_eq!(codes("blitz", &tripled), ["fab.copies"]);

    println!("✓ a card of another class, and an equipment in the deck, are refused");
    let mut foreign = classic.clone();
    foreign.cards[0] = card(&library, "scholar-s-rite-blue");
    foreign.cards[1] = card(&library, "plated-gauntlet");
    let mut found = codes("cc", &foreign);
    found.sort_unstable();
    assert_eq!(found, ["fab.arena_in_deck", "fab.not_hero_card"]);

    println!("✓ two copies of a legendary card are too many (8.3.6)");
    let legendary = written(serde_json::json!({"kind": "keyword", "keyword": "legendary"}));
    let mut doubled = classic.clone();
    doubled.cards[0] = legendary.clone();
    assert_eq!(codes("cc", &doubled), Vec::<&str>::new());
    doubled.cards[1] = legendary;
    assert_eq!(codes("cc", &doubled), ["fab.copies"]);

    println!("✓ a card with Aria's specialization is played by Aria and no other hero (8.3.7)");
    let special = written(serde_json::json!({
        "kind": "keyword",
        "keyword": "specialization",
        "filter": {"name": "Aria"},
    }));
    let mut aria = classic.clone();
    aria.cards[0] = special.clone();
    assert_eq!(codes("cc", &aria), Vec::<&str>::new());
    let mut recruit = blitz.clone();
    recruit.cards[0] = special;
    assert_eq!(codes("blitz", &recruit), ["fab.not_specialized"]);
}

/// A generic action card with this keyword ability.
fn written(ability: serde_json::Value) -> Arc<Behaviour> {
    let written = serde_json::json!({
        "name": "Keyword Card",
        "supertypes": ["generic"],
        "types": ["action"],
        "pitch": 1,
        "abilities": [ability],
    });
    Arc::new(serde_json::from_value(written).expect("the card reads"))
}
