//! The formats' deck rules: the same as the format documents state, and a deck that breaks
//! one is told which.

use std::path::PathBuf;
use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::library::Library;
use riffle_engine_fab::deck::{
    FORMATS, LEGENDS, LIVING_LEGEND, Legend, YOUNG_LIVING_LEGEND, format, problems,
};
use riffle_engine_fab::{Deck, GAME};
use riffle_engine_testing::release;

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
    codes_with(format_code, deck, LEGENDS)
}

/// The codes of a deck's problems, given these Living Legend points.
fn codes_with(format_code: &str, deck: &Deck, legends: &[Legend]) -> Vec<&'static str> {
    let format = format(format_code).expect("the format is known");
    problems(format, deck, legends)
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
        let fewest = main["min"]
            .as_integer()
            .and_then(|count| usize::try_from(count).ok());
        let most = main
            .get("max")
            .and_then(toml::Value::as_integer)
            .and_then(|count| usize::try_from(count).ok());
        let copies = document["limits"].as_array().unwrap()[0]["max"].as_integer();
        let young = text.contains("a young hero");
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
    let library = release(GAME);
    let classic = deck(library, "aria-edge-of-dawn", 60, 3);
    let blitz = deck(library, "brisk-recruit", 40, 2);
    println!("✓ a Classic Constructed deck of 60 cards with an adult hero is legal");
    assert_eq!(codes("cc", &classic), Vec::<&str>::new());
    println!("✓ a Blitz deck of 40 cards with a young hero is legal");
    assert_eq!(codes("blitz", &blitz), Vec::<&str>::new());

    println!("✓ a young hero is not a Classic Constructed hero, nor an adult one a Blitz hero");
    assert_eq!(
        codes("cc", &deck(library, "brisk-recruit", 60, 3)),
        ["fab.hero_invalid"]
    );
    assert_eq!(
        codes("commoner", &deck(library, "aria-edge-of-dawn", 40, 2)),
        ["fab.hero_invalid"]
    );

    println!("✓ 59 cards are too few for Classic Constructed, and 41 too many for Blitz");
    assert_eq!(
        codes("cc", &deck(library, "aria-edge-of-dawn", 59, 3)),
        ["fab.deck_size"]
    );
    assert_eq!(
        codes("blitz", &deck(library, "brisk-recruit", 41, 2)),
        ["fab.deck_size"]
    );

    println!(
        "✓ three copies of a card are too many for Blitz, the red and the blue being two cards"
    );
    let mut tripled = deck(library, "brisk-recruit", 40, 2);
    let (red, blue) = (
        card(library, "ember-strike-red"),
        card(library, "ember-strike-blue"),
    );
    tripled.cards[..4].clone_from_slice(&[red.clone(), red.clone(), blue.clone(), blue]);
    assert_eq!(codes("blitz", &tripled), Vec::<&str>::new());
    tripled.cards[4] = red;
    assert_eq!(codes("blitz", &tripled), ["fab.copies"]);

    println!("✓ a card of another class, and an equipment in the deck, are refused");
    let mut foreign = classic.clone();
    foreign.cards[0] = card(library, "scholar-s-rite-blue");
    foreign.cards[1] = card(library, "plated-gauntlet");
    let mut found = codes("cc", &foreign);
    found.sort_unstable();
    assert_eq!(found, ["fab.arena_in_deck", "fab.not_hero_card"]);

    println!("✓ an action card among the arena-cards a hero starts with is refused (4.1.4a)");
    let mut armed = classic.clone();
    armed.arena.push(card(library, "ember-strike-red"));
    assert_eq!(codes("cc", &armed), ["fab.not_arena"]);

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

    println!("✓ a card whose hero-metatype is Aria is played by Aria and no other hero (2.6.6)");
    let mut aria = classic.clone();
    aria.cards[0] = card(library, "dawnblade-rite-yellow");
    assert_eq!(codes("cc", &aria), Vec::<&str>::new());
    let mut recruit = blitz.clone();
    recruit.cards[0] = card(library, "dawnblade-rite-yellow");
    assert_eq!(codes("blitz", &recruit), ["fab.not_metatype"]);

    println!("✓ a macro is in no deck (1.5.2)");
    let mut macro_deck = classic.clone();
    macro_deck.cards[0] = card(library, "sanctum-of-dawn");
    assert_eq!(codes("cc", &macro_deck), ["fab.macro_in_deck"]);
}

#[test]
fn a_living_legend_is_retired_on_its_own_leaderboard_with_its_signature_weapons() {
    let library = release(GAME);
    let adult = deck(library, "aria-edge-of-dawn", 60, 3);
    let young = deck(library, "brisk-recruit", 40, 2);
    let (aria, recruit) = (adult.hero.name.as_str(), young.hero.name.as_str());
    let blade = [adult.arena[0].name.as_str()];
    let legend = |hero, young, points| Legend {
        hero,
        young,
        points,
        weapons: &[],
    };
    let signed = |young, points| Legend {
        weapons: &blade,
        ..legend("Someone Else", young, points)
    };
    let (adults, youngs) = (LIVING_LEGEND, YOUNG_LIVING_LEGEND);
    let legend_in_ll = deck(library, "brisk-recruit", 60, 3);
    let cases: [(&str, &str, &Deck, Legend, &[&str]); 14] = [
        (
            "an adult hero with 1,000 points is refused in Classic Constructed",
            "cc",
            &adult,
            legend(aria, false, adults),
            &["fab.hero_living_legend"],
        ),
        (
            "with one point fewer it is not a Living Legend, and is played",
            "cc",
            &adult,
            legend(aria, false, adults - 1),
            &[],
        ),
        (
            "a young hero with 500 points is refused in Blitz",
            "blitz",
            &young,
            legend(recruit, true, youngs),
            &["fab.hero_living_legend"],
        ),
        (
            "with one point fewer it is not a Living Legend, and is played",
            "blitz",
            &young,
            legend(recruit, true, youngs - 1),
            &[],
        ),
        (
            "Commoner retires no one",
            "commoner",
            &young,
            legend(recruit, true, youngs),
            &[],
        ),
        (
            "an adult Living Legend is played in the Living Legend format",
            "ll",
            &adult,
            legend(aria, false, adults),
            &[],
        ),
        (
            "the Living Legend format refuses a young hero",
            "ll",
            &legend_in_ll,
            legend(recruit, true, youngs),
            &["fab.hero_invalid"],
        ),
        (
            "points on the young leaderboard do not count in Classic Constructed",
            "cc",
            &adult,
            legend(aria, true, adults),
            &[],
        ),
        (
            "nor those on the adult leaderboard in Blitz",
            "blitz",
            &young,
            legend(recruit, false, adults),
            &[],
        ),
        (
            "an adult Living Legend's signature weapon is refused in Classic Constructed, under any hero",
            "cc",
            &adult,
            signed(false, adults),
            &["fab.signature_weapon"],
        ),
        (
            "it is played while its hero is not a Living Legend",
            "cc",
            &adult,
            signed(false, adults - 1),
            &[],
        ),
        (
            "it is played in the Living Legend format",
            "ll",
            &adult,
            signed(false, adults),
            &[],
        ),
        (
            "a young Living Legend's signature weapon is refused in Blitz",
            "blitz",
            &young,
            signed(true, youngs),
            &["fab.signature_weapon"],
        ),
        (
            "and played in Classic Constructed, a leaderboard of its own",
            "cc",
            &adult,
            signed(true, youngs),
            &[],
        ),
    ];
    for (what, code, deck, legend, expected) in cases {
        println!("✓ {what} (9.4)");
        assert_eq!(codes_with(code, deck, &[legend]), expected, "{what}");
    }

    println!("✓ a refused hero and its weapon name the hero, its points, and the weapon's hero");
    let retired = Legend {
        weapons: &blade,
        ..legend(aria, false, 1200)
    };
    let found = problems(format("cc").unwrap(), &adult, &[retired]);
    let named: Vec<_> = (found.iter())
        .map(|problem| (problem.code, serde_json::json!(problem.params)))
        .collect();
    assert_eq!(
        named,
        [
            (
                "fab.hero_living_legend",
                serde_json::json!({"card": aria, "points": 1200})
            ),
            (
                "fab.signature_weapon",
                serde_json::json!({"card": blade[0], "hero": aria})
            ),
        ]
    );
}

#[test]
fn a_specialization_names_the_hero_by_its_moniker() {
    let library = release(GAME);
    let hero = |name: &str| {
        let written = serde_json::json!({
            "name": name,
            "supertypes": ["light", "warrior"],
            "types": ["hero"],
            "life": 40,
            "intellect": 4,
        });
        Arc::new(serde_json::from_value::<Behaviour>(written).expect("the hero reads"))
    };
    let special = |moniker: &str| {
        written(serde_json::json!({
            "kind": "keyword",
            "keyword": "specialization",
            "filter": {"name": moniker},
        }))
    };
    let cases = [
        ("Ser Boltyn, Breaker of Dawn", "Boltyn", true),
        ("Data Doll MKII", "Data Doll", true),
        ("Dorinthea Ironsong", "dorinthea", true),
        ("Dorinthea Ironsong", "Dori", false),
        ("Blasmophet, the Soul Harvester", "Harvester", false),
    ];
    for (name, moniker, legal) in cases {
        println!("✓ {moniker} is the moniker of {name}: {legal} (2.7.3, 2.7.5, 8.3.7)");
        let mut cc = deck(library, "aria-edge-of-dawn", 60, 3);
        cc.hero = hero(name);
        cc.cards[0] = special(moniker);
        let expected: &[&str] = if legal { &[] } else { &["fab.not_specialized"] };
        assert_eq!(codes("cc", &cc), expected);
    }
}

/// A generic action card with this keyword ability.
fn written(ability: serde_json::Value) -> Arc<Behaviour> {
    let written = serde_json::json!({
        "name": "Keyword Card",
        "types": ["action"],
        "pitch": 1,
        "abilities": [ability],
    });
    Arc::new(serde_json::from_value(written).expect("the card reads"))
}
