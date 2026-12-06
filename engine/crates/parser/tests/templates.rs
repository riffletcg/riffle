//! The parser against the hand-written behaviours: for cards whose every line it reads, it
//! writes the behaviour a person wrote; for a line it cannot read, it writes nothing.

use std::path::PathBuf;

use riffle_engine::language::{Source, Status};
use riffle_engine_mtg::Library;
use riffle_engine_parser::{Card, parse};

fn library() -> Library {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../behaviours/mtg");
    Library::read(&folder).expect("the behaviours release reads")
}

fn card(
    name: &str,
    cost: &str,
    type_line: &str,
    text: &str,
    power_toughness: Option<(&str, &str)>,
) -> Card {
    Card {
        name: name.to_owned(),
        mana_cost: Some(cost.to_owned()),
        type_line: type_line.to_owned(),
        oracle_text: Some(text.to_owned()),
        power: power_toughness.map(|(power, _)| power.to_owned()),
        toughness: power_toughness.map(|(_, toughness)| toughness.to_owned()),
        loyalty: None,
    }
}

#[test]
fn a_card_read_whole_has_the_behaviour_a_person_wrote_for_it() {
    let library = library();
    let cards = [
        card(
            "Lightning Bolt",
            "{R}",
            "Instant",
            "Lightning Bolt deals 3 damage to any target.",
            None,
        ),
        card(
            "Giant Growth",
            "{G}",
            "Instant",
            "Target creature gets +3/+3 until end of turn.",
            None,
        ),
        card(
            "Disenchant",
            "{1}{W}",
            "Instant",
            "Destroy target artifact or enchantment.",
            None,
        ),
        card(
            "Raise the Alarm",
            "{1}{W}",
            "Instant",
            "Create two 1/1 white Soldier creature tokens.",
            None,
        ),
        card(
            "Raging Goblin",
            "{R}",
            "Creature — Goblin Berserker",
            "Haste (This creature can attack and {T} as soon as it comes under your control.)",
            Some(("1", "1")),
        ),
        card(
            "Llanowar Elves",
            "{G}",
            "Creature — Elf Druid",
            "{T}: Add {G}.",
            Some(("1", "1")),
        ),
        card(
            "Grizzly Bears",
            "{1}{G}",
            "Creature — Bear",
            "",
            Some(("2", "2")),
        ),
        card(
            "Guttersnipe",
            "{2}{R}",
            "Creature — Goblin Shaman",
            "Whenever you cast an instant or sorcery spell, Guttersnipe deals 2 damage to each opponent.",
            Some(("2", "2")),
        ),
    ];
    for card in cards {
        let written = library
            .named(&card.name)
            .expect("the card has a hand-written behaviour");
        let parsed =
            parse(&card, "item").unwrap_or_else(|unread| panic!("{}: {unread:?}", card.name));
        assert_eq!(
            (parsed.source, parsed.status),
            (Source::Parsed, Status::Written)
        );
        assert_eq!(*parsed.behaviour, *written, "{}", card.name);
        println!("✓ {} reads as the behaviour written by hand", card.name);
    }
}

#[test]
fn the_wordings_before_and_after_bloomburrow_read_alike() {
    let after = card(
        "Elvish Visionary",
        "{1}{G}",
        "Creature — Elf Shaman",
        "When this creature enters, draw a card.",
        Some(("1", "1")),
    );
    let before = Card {
        oracle_text: Some("When Elvish Visionary enters the battlefield, draw a card.".to_owned()),
        ..after.clone()
    };
    let (after, before) = (
        parse(&after, "item").unwrap(),
        parse(&before, "item").unwrap(),
    );
    assert_eq!(after.behaviour, before.behaviour);
}

#[test]
fn a_line_that_is_not_read_is_named_and_the_card_gets_no_behaviour() {
    let lotus = card(
        "Black Lotus",
        "{0}",
        "Artifact",
        "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
        None,
    );
    let unread = parse(&lotus, "item")
        .expect_err("sacrificing as a cost and mana of a chosen colour are not read");
    assert_eq!(
        unread,
        ["{T}, Sacrifice Black Lotus: Add three mana of any one color."]
    );

    let half = card(
        "Two Lines",
        "{1}{U}",
        "Sorcery",
        "Draw two cards.\nEach opponent mills a card for each Island you control.",
        None,
    );
    assert_eq!(
        parse(&half, "item").unwrap_err().len(),
        1,
        "one of two lines read is no behaviour"
    );
}
