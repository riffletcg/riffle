//! The characteristics a game keeps between changes are those the state gives: an effect
//! that reads a player's life, counters, what has happened, or the top of a library sees
//! each change as it happens, and effects apply in the order of their layers and
//! timestamps.

use std::sync::Arc;

use riffle_engine::language::{self, Behaviour, Document};
use riffle_engine::library::Library;
use riffle_engine::rng::{Stream, Use};
use riffle_engine::word;
use riffle_engine::{Event, First, Game, Move, ObjectId, Zone};
use riffle_engine_mtg::scenario::Scenario;
use riffle_engine_mtg::{GAME, new_game};
use riffle_engine_testing::release;

/// A creature card with one static ability that makes a continuous effect.
fn creature(name: &str, power: i32, ability: &str) -> Document {
    let document = format!(
        r#"{{"language_version": "{}", "item_id": "{name}", "source": "hand-written",
            "status": "executes", "behaviour": {{"name": "{name}", "cost": "{{2}}",
            "types": ["creature"], "power": {power}, "toughness": 4,
            "abilities": [{{"kind": "static", {ability}}}]}}}}"#,
        language::VERSION
    );
    language::read(&document).expect("the test card reads")
}

/// This creature's power is equal to your life total.
fn mirror_of_life() -> Document {
    let modify = r#"{"set_power_toughness": [{"life": "you"}, 4]}"#;
    let ability =
        format!(r#""effect": {{"continuous": {{"affects": "this", "modify": [{modify}]}}}}"#);
    creature("Mirror of Life", 0, &ability)
}

/// This creature's power is equal to the number of poison counters you have.
fn venom_gauge() -> Document {
    let modify =
        r#"{"set_power_toughness": [{"counters": {"of": "you", "counter": "poison"}}, 4]}"#;
    let ability =
        format!(r#""effect": {{"continuous": {{"affects": "this", "modify": [{modify}]}}}}"#);
    creature("Venom Gauge", 0, &ability)
}

/// As long as you were dealt damage this turn, this creature gets +2/+0.
fn grudge_keeper() -> Document {
    creature(
        "Grudge Keeper",
        1,
        r#""condition": {"damaged": {"who": "you"}},
           "effect": {"continuous": {"affects": "this", "modify": [{"add_power_toughness": [2, 0]}]}}"#,
    )
}

/// As long as the top card of your library is a land, this creature gets +1/+0.
fn top_watcher() -> Document {
    creature(
        "Top Watcher",
        1,
        r#""condition": {"matches": {"what": {"top": "you"}, "filter": {"types": ["land"]}}},
           "effect": {"continuous": {"affects": "this", "modify": [{"add_power_toughness": [1, 0]}]}}"#,
    )
}

/// Creatures you control have base power and toughness of the given numbers.
fn setter(name: &str, size: i32) -> Document {
    let ability = format!(
        r#""effect": {{"continuous": {{"affects": {{"each": {{"types": ["creature"], "controller": "you", "other": true}}}},
            "modify": [{{"set_power_toughness": [{size}, {size}]}}]}}}}"#
    );
    creature(name, 0, &ability)
}

/// Other creatures you control get +1/+1.
fn anthem() -> Document {
    creature(
        "Anthem Bearer",
        0,
        r#""effect": {"continuous": {"affects": {"each": {"types": ["creature"], "controller": "you", "other": true}},
            "modify": [{"add_power_toughness": [1, 1]}]}}"#,
    )
}

fn library(cards: impl IntoIterator<Item = Document>) -> Library {
    cards.into_iter().fold(release(GAME).clone(), Library::with)
}

/// Run a scenario with the release and the cards given, and fail with what went wrong.
fn passes(scenario: &str, cards: impl IntoIterator<Item = Document>) {
    let scenario = Scenario::read(scenario).expect("the scenario reads");
    let problems = scenario.run(&library(cards));
    assert!(problems.is_empty(), "{}: {problems:#?}", scenario.name);
}

/// Player 0 attacks player 1 with the creature named, and combat damage is dealt.
fn attack(name: &str, attacker: &str, players: &str, expect: &str) -> String {
    format!(
        r#"{{"name": "{name}", "rules": ["613"], "about": "{name}",
            "setup": {{"players": {players}}},
            "steps": [
                {{"begin": {{"step": "declare_attackers", "choose": [
                    {{"attack": {{"creature": "{attacker}", "attacks": "player 1"}}}}]}}}},
                {{"begin": {{"step": "combat_damage"}}}},
                {{"expect": {expect}}}
            ]}}"#
    )
}

#[test]
fn power_equal_to_a_life_total_follows_life_gained_and_lost() {
    let scenario = attack(
        "life",
        "Vital Legionary",
        r#"[{"battlefield": ["Vital Legionary", "Mirror of Life"]},
            {"battlefield": ["Mirror of Life"]}]"#,
        r#"{"life": [22, 18], "battlefield": [
            {"name": "Mirror of Life", "controller": 0, "power": 22},
            {"name": "Mirror of Life", "controller": 1, "power": 18}]}"#,
    );
    passes(&scenario, [mirror_of_life()]);
}

#[test]
fn power_equal_to_poison_counters_follows_infect_damage() {
    let scenario = attack(
        "poison",
        "Infect Adept",
        r#"[{"battlefield": ["Infect Adept"]}, {"battlefield": ["Venom Gauge"]}]"#,
        r#"{"counters": [{}, {"poison": 2}], "battlefield": [{"name": "Venom Gauge", "power": 2}]}"#,
    );
    passes(&scenario, [venom_gauge()]);
}

#[test]
fn an_effect_that_reads_damage_dealt_this_turn_follows_damage_to_a_player() {
    let scenario = attack(
        "damaged",
        "Infect Adept",
        r#"[{"battlefield": ["Infect Adept"]}, {"battlefield": ["Grudge Keeper"]}]"#,
        r#"{"battlefield": [{"name": "Grudge Keeper", "power": 3}]}"#,
    );
    passes(&scenario, [grudge_keeper()]);
}

fn behaviour(library: &Library, name: &str) -> Arc<Behaviour> {
    library.named(name).expect("the card has a behaviour")
}

fn power(game: &Game, id: ObjectId) -> Option<i32> {
    game.chars(id).and_then(|chars| chars.power)
}

#[test]
fn an_effect_that_reads_the_top_of_a_library_follows_a_shuffle() {
    let library = library([top_watcher()]);
    let deck = ["Forest", "Grizzly Bears", "Forest", "Grizzly Bears"]
        .map(|name| behaviour(&library, name));
    let mut game = new_game(&[deck.to_vec(), Vec::new()], Stream::new(0, Use::Games, 0));
    let watcher = game.add_card(0, behaviour(&library, "Top Watcher"), Zone::BATTLEFIELD);
    let top_is_land = |game: &Game| {
        let top = game.player(0).library.last().copied();
        top.and_then(|id| game.chars(id))
            .is_some_and(|chars| chars.is(word!("land")))
    };
    for _v in 0..32 {
        assert_eq!(
            power(&game, watcher),
            Some(1 + i32::from(top_is_land(&game)))
        );
        game.shuffle_library(0);
    }
    game.check().expect("the game is whole");
}

#[test]
fn effects_apply_in_layer_order_and_by_timestamp_within_a_layer() {
    let library = library([
        setter("Small Setter", 1),
        setter("Large Setter", 3),
        anthem(),
    ]);
    let card = |name| behaviour(&library, name);
    let mut game = new_game(&[Vec::new(), Vec::new()], Stream::new(0, Use::Games, 0));
    // The anthem is the oldest effect, and still applies after both that set the size.
    game.add_card(0, card("Anthem Bearer"), Zone::BATTLEFIELD);
    let bear = game.add_card(0, card("Grizzly Bears"), Zone::BATTLEFIELD);
    let small = game.add_card(0, card("Small Setter"), Zone::BATTLEFIELD);
    game.add_card(0, card("Large Setter"), Zone::BATTLEFIELD);
    assert_eq!(power(&game, bear), Some(4));
    // The Small Setter comes back as a new object, newer than the Large Setter.
    game.perform(Event::Move(Move::to(small, Zone::HAND)), &mut First);
    let small = game.player(0).hand[0];
    game.perform(Event::Move(Move::to(small, Zone::BATTLEFIELD)), &mut First);
    assert_eq!(power(&game, bear), Some(2));
    game.check().expect("the game is whole");
}

#[test]
fn an_object_that_moves_gets_a_number_never_used_and_every_other_keeps_its_own() {
    let library = library([]);
    let mut game = new_game(&[Vec::new(), Vec::new()], Stream::new(0, Use::Games, 0));
    let bears: Vec<ObjectId> = (0..5)
        .map(|_v| game.add_card(0, behaviour(&library, "Grizzly Bears"), Zone::BATTLEFIELD))
        .collect();
    let newest = bears.iter().max().copied();
    game.perform(Event::Move(Move::to(bears[0], Zone::GRAVEYARD)), &mut First);
    let moved = game.player(0).graveyard[0];
    assert!(Some(moved) > newest, "{moved:?} reuses a number");
    assert!(game.object(bears[0]).is_none());
    for id in &bears[1..] {
        assert_eq!(game.object(*id).map(|object| object.id), Some(*id));
    }
    let numbers: Vec<ObjectId> = game.objects().map(|object| object.id).collect();
    assert!(
        numbers.is_sorted(),
        "objects are in the order of their numbers"
    );
    assert_eq!(numbers.len(), bears.len());
    game.check().expect("the game is whole");
}
