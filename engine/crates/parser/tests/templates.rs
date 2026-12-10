//! The parser's templates and refusals, and the parser against the hand-written behaviours:
//! for cards whose every line it reads, it writes the behaviour a person wrote; for a line it
//! cannot read, it writes a document that names the line and does nothing.

use std::sync::Arc;

use riffle_engine::language::{self, Ability, Source, Status};
use riffle_engine_mtg::GAME;
use riffle_engine_parser::{Card, VERSION, parse, released};
use riffle_engine_testing::release;
use serde_json::{Value, json};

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

/// An instant named Test Card.
fn instant(text: &str) -> Card {
    card("Test Card", "{1}", "Instant", text, None)
}

/// A creature named Test Card.
fn creature(text: &str) -> Card {
    card(
        "Test Card",
        "{1}",
        "Creature — Test",
        text,
        Some(("1", "1")),
    )
}

/// A spell that does what the effects say, with the targets it names.
fn spell(targets: Value, effects: Value) -> Result<Value, Vec<&'static str>> {
    let mut spell = json!({"kind": "spell", "effects": effects});
    if targets != json!([]) {
        spell["targets"] = targets;
    }
    Ok(json!([spell]))
}

/// A permanent's one ability.
fn one(ability: Value) -> Result<Value, Vec<&'static str>> {
    Ok(json!([ability]))
}

#[test]
fn each_template_reads_and_each_refusal_names_what_it_could_not_read() {
    let creatures = json!({"objects": {"types": ["creature"]}});
    let any =
        json!({"players": true, "objects": {"types": ["creature", "planeswalker", "battle"]}});
    let rows: Vec<(Card, Result<Value, Vec<&str>>)> = vec![
        (
            creature("Flying, vigilance"),
            Ok(json!([
                {"kind": "keyword", "keyword": "flying"},
                {"kind": "keyword", "keyword": "vigilance"},
            ])),
        ),
        (
            creature("Protection from red"),
            one(
                json!({"kind": "keyword", "keyword": "protection", "filter": {"colours": ["red"]}}),
            ),
        ),
        (
            creature(
                "Haste (This creature can attack and {T} as soon as it comes under your control.)",
            ),
            one(json!({"kind": "keyword", "keyword": "haste"})),
        ),
        (creature(""), Ok(json!([]))),
        (
            instant("Draw two cards."),
            spell(json!([]), json!([{"draw": {"count": 2}}])),
        ),
        (
            instant("You gain 4 life."),
            spell(json!([]), json!([{"gain_life": {"amount": 4}}])),
        ),
        (
            instant("Scry 2. Draw a card."),
            spell(
                json!([]),
                json!([{"scry": {"count": 2}}, {"draw": {"count": 1}}]),
            ),
        ),
        (
            instant("Surveil 2."),
            spell(json!([]), json!([{"surveil": {"count": 2}}])),
        ),
        (
            instant("Destroy target nonland permanent."),
            spell(
                json!([{"objects": {"not_types": ["land"]}}]),
                json!([{"destroy": {"what": {"target": 0}}}]),
            ),
        ),
        (
            instant("Exile target creature or planeswalker."),
            spell(
                json!([{"objects": {"types": ["creature", "planeswalker"]}}]),
                json!([{"exile": {"what": {"target": 0}}}]),
            ),
        ),
        (
            instant("Destroy target artifact, enchantment, or land."),
            spell(
                json!([{"objects": {"types": ["artifact", "enchantment", "land"]}}]),
                json!([{"destroy": {"what": {"target": 0}}}]),
            ),
        ),
        (
            instant("Tap all creatures. Untap target land."),
            spell(
                json!([{"objects": {"types": ["land"]}}]),
                json!([
                    {"tap": {"what": {"each": {"types": ["creature"]}}}},
                    {"untap": {"what": {"target": 0}}},
                ]),
            ),
        ),
        (
            instant("Counter target spell."),
            spell(
                json!([{"objects": {"zone": "stack", "types": [
                    "artifact", "battle", "creature", "enchantment", "planeswalker", "instant", "sorcery"
                ]}}]),
                json!([{"counter": {"what": {"target": 0}}}]),
            ),
        ),
        (
            instant("Create two 1/1 red and white Soldier creature tokens."),
            spell(
                json!([]),
                json!([{"create_tokens": {"count": 2, "token": {
                    "name": "Soldier",
                    "colours": ["red", "white"],
                    "types": ["creature"],
                    "subtypes": ["soldier"],
                    "power": 1,
                    "toughness": 1,
                }}}]),
            ),
        ),
        (
            instant("Test Card deals 3 damage to any target."),
            spell(
                json!([any]),
                json!([{"damage": {"amount": 3, "to": {"target": 0}}}]),
            ),
        ),
        (
            instant("Test Card deals 1 damage to each creature."),
            spell(
                json!([]),
                json!([{"damage": {"amount": 1, "to": {"each": {"types": ["creature"]}}}}]),
            ),
        ),
        (
            instant("Each opponent loses 2 life. Target player loses 1 life."),
            spell(
                json!([{"players": true}]),
                json!([
                    {"lose_life": {"who": "opponents", "amount": 2}},
                    {"lose_life": {"who": {"target": 0}, "amount": 1}},
                ]),
            ),
        ),
        (
            instant("Return target creature to its owner's hand."),
            spell(
                json!([creatures]),
                json!([{"return": {"what": {"target": 0}, "to": "hand"}}]),
            ),
        ),
        (
            instant("Target creature gets -2/-2 until end of turn."),
            spell(
                json!([creatures]),
                json!([{"continuous": {
                    "affects": {"target": 0},
                    "modify": [{"add_power_toughness": [-2, -2]}],
                }}]),
            ),
        ),
        (
            instant("Put two +1/+1 counters on target creature."),
            spell(
                json!([creatures]),
                json!([{"put_counters": {"what": {"target": 0}, "counter": "+1/+1", "count": 2}}]),
            ),
        ),
        (
            creature("When Test Card enters, you gain 3 life."),
            one(json!({
                "kind": "triggered",
                "when": {"moves": {"what": "this", "to": "battlefield"}},
                "effects": [{"gain_life": {"amount": 3}}],
            })),
        ),
        (
            creature("When this creature enters the battlefield, draw a card."),
            one(json!({
                "kind": "triggered",
                "when": {"moves": {"what": "this", "to": "battlefield"}},
                "effects": [{"draw": {"count": 1}}],
            })),
        ),
        (
            creature("Whenever Test Card attacks, it gets +1/+0 until end of turn."),
            one(json!({
                "kind": "triggered",
                "when": {"attacks": {"what": "this"}},
                "effects": [{"continuous": {
                    "affects": "this",
                    "modify": [{"add_power_toughness": [1, 0]}],
                }}],
            })),
        ),
        (
            creature("When Test Card dies, each player loses 1 life."),
            one(json!({
                "kind": "triggered",
                "when": {"moves": {"what": "this", "from": "battlefield", "to": "graveyard"}},
                "effects": [{"lose_life": {"who": "players", "amount": 1}}],
            })),
        ),
        (
            creature("At the beginning of your upkeep, surveil 1."),
            one(json!({
                "kind": "triggered",
                "when": {"begins": {"step": "upkeep", "whose": "you"}},
                "effects": [{"surveil": {"count": 1}}],
            })),
        ),
        (
            creature(
                "Whenever you cast an instant or sorcery spell, Test Card deals 1 damage to you.",
            ),
            one(json!({
                "kind": "triggered",
                "when": {"casts": {"who": "you", "what": {"types": ["instant", "sorcery"]}}},
                "effects": [{"damage": {"amount": 1, "to": "you"}}],
            })),
        ),
        (
            creature("{T}: Add {G}."),
            one(json!({
                "kind": "activated",
                "cost": {"tap": true},
                "effects": [{"add_mana": {"mana": "{G}"}}],
            })),
        ),
        (
            creature("{2}, {T}: Draw a card."),
            one(json!({
                "kind": "activated",
                "cost": {"mana": "{2}", "tap": true},
                "effects": [{"draw": {"count": 1}}],
            })),
        ),
        (
            card(
                "Jaya Ballard, Task Mage",
                "{1}{R}{R}",
                "Legendary Creature — Human Spellshaper",
                "{R}, {T}: Jaya Ballard deals 5 damage to any target.",
                Some(("2", "2")),
            ),
            one(json!({
                "kind": "activated",
                "cost": {"mana": "{R}", "tap": true},
                "targets": [any],
                "effects": [{"damage": {"amount": 5, "to": {"target": 0}}}],
            })),
        ),
        (
            card("", "{U}", "Instant", "Draw a card.", None),
            spell(json!([]), json!([{"draw": {"count": 1}}])),
        ),
        (
            card(
                "Fire // Ice",
                "{1}{R} // {1}{U}",
                "Instant // Instant",
                "",
                None,
            ),
            Err(vec!["a card of more than one face"]),
        ),
        (
            card(
                "Test Card",
                "{1}",
                "Tribal Instant — Goblin",
                "Draw a card.",
                None,
            ),
            Err(vec!["the type line Tribal Instant — Goblin"]),
        ),
        (
            card(
                "Test Card",
                "{1}{G}",
                "Creature — Lhurgoyf",
                "",
                Some(("*", "1+*")),
            ),
            Err(vec!["power *", "toughness 1+*"]),
        ),
        (
            card("Test Card", "{HW}", "Instant", "Draw a card.", None),
            Err(vec!["the mana cost {HW}"]),
        ),
        (
            card(
                "Black Lotus",
                "{0}",
                "Artifact",
                "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
                None,
            ),
            Err(vec![
                "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
            ]),
        ),
        (
            card(
                "Test Card",
                "{1}",
                "Sorcery",
                "Draw two cards.\nEach opponent mills a card for each Island you control.",
                None,
            ),
            Err(vec![
                "Each opponent mills a card for each Island you control.",
            ]),
        ),
        (
            creature("{T}: Add {G} or {W}."),
            Err(vec!["{T}: Add {G} or {W}."]),
        ),
        (
            creature("{Q}: Draw a card."),
            Err(vec!["{Q}: Draw a card."]),
        ),
        (
            instant("Another Card deals 2 damage to any target."),
            Err(vec!["Another Card deals 2 damage to any target."]),
        ),
        (
            instant("Draw eleven cards."),
            Err(vec!["Draw eleven cards."]),
        ),
    ];
    for (card, expected) in rows {
        let released = released(&card, "item");
        let document = &released.document;
        let written = serde_json::to_string(document).expect("a document is written");
        let reread = language::read(&written).expect("what the parser writes reads");
        assert_eq!(&reread, document, "{} reads back as written", card.name);
        assert_eq!(released.parser_version, VERSION);
        assert_eq!(document.parser_version.as_deref(), Some(VERSION));
        assert_eq!(document.unread, released.unread);
        assert_eq!(
            (document.item_id.as_str(), document.status),
            ("item", Status::Written)
        );
        assert_eq!(document.behaviour.name, card.name);
        match expected {
            Ok(abilities) => {
                let abilities: Vec<Arc<Ability>> =
                    serde_json::from_value(abilities).expect("the expected abilities read");
                assert_eq!(released.unread, Vec::<String>::new(), "{card:?}");
                assert_eq!(document.source, Source::Parsed);
                assert_eq!(document.behaviour.abilities, abilities, "{card:?}");
                assert_eq!(parse(&card, "item").as_ref(), Ok(document));
            }
            Err(lines) => {
                assert_eq!(released.unread, lines, "{card:?}");
                assert_eq!(document.source, Source::NeedsEngineChange);
                assert!(document.behaviour.abilities.is_empty());
                assert_eq!(parse(&card, "item").unwrap_err(), lines);
            }
        }
    }
}

#[test]
fn a_card_read_whole_has_the_behaviour_a_person_wrote_for_it() {
    let library = release(GAME);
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
