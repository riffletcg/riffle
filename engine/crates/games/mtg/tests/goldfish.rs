//! Goldfish games on decks stacked by hand, each with the answer worked out beside it.

use std::sync::Arc;

use riffle_engine::goldfish::{Outcome, PILOT, Setup, first_turn};
use riffle_engine::language::Behaviour;
use riffle_engine::policy::{self, Params, Seated};
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{First, Game, What};
use riffle_engine_mtg::{Curve, GAME, goldfish, new_game, play_out};
use riffle_engine_testing::release;

/// A game in which the pilot's library is the named cards, top first, and the first seven
/// are drawn without a shuffle.
fn stacked(cards: &[&str], setup: Setup) -> Game {
    let library = release(GAME);
    let deck: Vec<_> = cards
        .iter()
        .map(|name| library.named(name).expect("the card has a behaviour"))
        .collect();
    let mut game = new_game(&[deck, Vec::new()], Stream::new(0, Use::Games, 0));
    for _ in 0..7 {
        game.draw(PILOT, &mut First);
    }
    play_out(&mut game, setup, &mut Curve::default());
    game.check().expect("the game is whole");
    game
}

fn with_mountains(hand: &[&'static str], more: usize) -> Vec<&'static str> {
    hand.iter()
        .copied()
        .chain(std::iter::repeat_n("Mountain", more))
        .collect()
}

#[test]
fn a_burn_hand_deals_twenty_damage_on_turn_eight() {
    // On the play. Turn 1: Mountain, Raging Goblin, which has haste and attacks: 1.
    // Turn 2: Mountain, two Lightning Bolts at the opponent, the Goblin attacks: 1 + 6 + 1 = 8.
    // Turn 3: Mountain, the second Goblin, both attack: 10. Then 2 a turn: 12, 14, 16, 18, 20.
    let hand = [
        "Mountain",
        "Mountain",
        "Mountain",
        "Raging Goblin",
        "Lightning Bolt",
        "Lightning Bolt",
        "Raging Goblin",
    ];
    let setup = Setup {
        turns: 10,
        on_the_play: true,
    };
    let game = stacked(&with_mountains(&hand, 10), setup);
    let turn = |outcome: Outcome| first_turn(&game, &outcome);
    assert_eq!(turn(Outcome::Damage(1)), Some(1));
    assert_eq!(turn(Outcome::Damage(8)), Some(2));
    assert_eq!(turn(Outcome::Damage(9)), Some(3));
    assert_eq!(turn(Outcome::Damage(20)), Some(8));
    assert_eq!(turn(Outcome::Damage(21)), None);
    assert_eq!(turn(Outcome::Cast("Raging Goblin".to_owned())), Some(1));
    assert_eq!(turn(Outcome::Cast("Lightning Bolt".to_owned())), Some(2));
    assert_eq!(turn(Outcome::Cast("Grizzly Bears".to_owned())), None);
    assert_eq!(turn(Outcome::Lands(3)), Some(3));
    assert_eq!(game.player(1).life, 0);
    assert!(game.player(1).lost);
    assert_eq!(
        game.turn, 8,
        "the game ends when the opponent's life is gone"
    );
}

#[test]
fn a_goldfish_game_plays_on_after_a_restart() {
    // A sorcery that restarts the game is cast on the first turn. The new game is dealt and
    // played on: its turns are numbered from the first again, while every turn played
    // counts towards the setup's turns.
    let restart: Behaviour = serde_json::from_value(serde_json::json!({
        "name": "Restart",
        "cost": "{R}",
        "types": ["sorcery"],
        "abilities": [{"kind": "spell", "effects": [{"restart": {}}]}],
    }))
    .expect("the behaviour reads");
    let library = release(GAME);
    let mountain = library.named("Mountain").expect("the card has a behaviour");
    let mut deck = vec![Arc::clone(&mountain), Arc::new(restart)];
    deck.extend(std::iter::repeat_n(mountain, 30));
    let mut game = new_game(&[deck, Vec::new()], Stream::new(0, Use::Games, 0));
    for _ in 0..7 {
        game.draw(PILOT, &mut First);
    }
    let setup = Setup {
        turns: 4,
        on_the_play: true,
    };
    play_out(&mut game, setup, &mut Curve::default());
    game.check().expect("the game is whole");
    let kept = game
        .history
        .iter()
        .filter(|happened| happened.player == PILOT && matches!(happened.what, What::Kept(_)));
    assert_ne!(kept.count(), 0, "the restarted game dealt the pilot a hand");
    assert_eq!(game.turns_played, 4);
    assert!(game.turn < 4, "the new game's turns are numbered afresh");
    assert!(!game.over());
}

#[test]
fn a_creature_waits_a_turn_to_attack() {
    // On the draw. Turn 1: Forest. Turn 2: Forest, Grizzly Bears. Turn 3: the Bears attack
    // for 2, and again each turn after.
    let hand = [
        "Forest",
        "Forest",
        "Grizzly Bears",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ];
    let cards: Vec<&str> = hand
        .iter()
        .copied()
        .chain(std::iter::repeat_n("Forest", 6))
        .collect();
    let game = stacked(
        &cards,
        Setup {
            turns: 5,
            on_the_play: false,
        },
    );
    assert_eq!(
        first_turn(&game, &Outcome::Cast("Grizzly Bears".to_owned())),
        Some(2)
    );
    assert_eq!(first_turn(&game, &Outcome::Damage(1)), Some(3));
    assert_eq!(first_turn(&game, &Outcome::Damage(4)), Some(4));
    assert_eq!(game.player(1).life, 20 - 6);
    assert_eq!(
        game.player(PILOT).hand.len(),
        7 + 5 - 5 - 1,
        "seven, five draws, five lands, one spell"
    );
}

#[test]
fn a_creature_tapped_for_mana_does_not_attack() {
    // On the play. Turn 1: Forest, Llanowar Elves. Turn 2: Forest, and Grizzly Bears paid
    // for with the first Forest and the Elves, so nothing attacks. Turn 3: Forest; the
    // Elves and the Bears attack for 3.
    let hand = [
        "Forest",
        "Llanowar Elves",
        "Grizzly Bears",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ];
    let cards: Vec<&str> = hand
        .iter()
        .copied()
        .chain(std::iter::repeat_n("Forest", 6))
        .collect();
    let game = stacked(
        &cards,
        Setup {
            turns: 3,
            on_the_play: true,
        },
    );
    assert_eq!(
        first_turn(&game, &Outcome::Cast("Llanowar Elves".to_owned())),
        Some(1)
    );
    assert_eq!(
        first_turn(&game, &Outcome::Cast("Grizzly Bears".to_owned())),
        Some(2)
    );
    assert_eq!(first_turn(&game, &Outcome::Damage(1)), Some(3));
    assert_eq!(game.player(1).life, 20 - 3);
}

#[test]
fn a_hand_with_no_land_is_sent_back_and_one_card_goes_to_the_bottom() {
    // Sixty Mountains can only be kept, so a deck with none is the one that mulligans:
    // the default table keeps any hand at the fourth look.
    let library = release(GAME);
    let bolt = library
        .named("Lightning Bolt")
        .expect("the card has a behaviour");
    let deck = vec![bolt; 60];
    let stream = Stream::new(7, Use::Games, 0);
    let game = goldfish(
        &deck,
        stream,
        Setup {
            turns: 1,
            on_the_play: true,
        },
        &mut Curve::default(),
    );
    assert_eq!(game.player(PILOT).mulligans, 3);
    assert_eq!(
        game.player(PILOT).hand.len(),
        4,
        "seven cards less three put on the bottom"
    );
    assert_eq!(game.player(PILOT).library.len(), 56);
    assert_eq!(first_turn(&game, &Outcome::Lands(1)), None);
    game.check().expect("the game is whole");
}

#[test]
fn a_player_who_draws_from_an_empty_library_loses() {
    let cards = ["Forest"; 8];
    let game = stacked(
        &cards,
        Setup {
            turns: 5,
            on_the_play: false,
        },
    );
    // Turn 1 draws the eighth card; turn 2 has none to draw.
    assert!(game.player(PILOT).lost);
    assert_eq!(game.turn, 2);
}

#[test]
fn the_pilot_built_by_name_plays_as_the_pilot_made_directly() {
    let library = release(GAME);
    let deck = library.deck([
        ("mountain", 24),
        ("lightning-bolt", 20),
        ("raging-goblin", 16),
    ]);
    let setup = Setup {
        turns: 6,
        on_the_play: true,
    };
    let keep = serde_json::json!({"keep": [[3, 4]]});
    let Some(params) = keep.as_object() else {
        unreachable!("the parameters are an object")
    };
    let seated = Seated {
        seed: 1,
        seat: PILOT,
        turns: 6,
    };
    let mut built = policy::build("curve", Some("2"), params, seated, &[Curve::KNOWN])
        .expect("Magic's pilot is built by name");
    let mut made = Curve { keep: vec![(3, 4)] };
    for game in 0..20 {
        let by_name = goldfish(
            &deck,
            Stream::new(9, Use::Games, game),
            setup,
            built.as_mut(),
        );
        let direct = goldfish(&deck, Stream::new(9, Use::Games, game), setup, &mut made);
        assert_eq!(by_name.history, direct.history);
    }
    let none = Params::new();
    let any = policy::build("curve", None, &none, seated, &[Curve::KNOWN]).unwrap();
    assert_eq!(any.named(), ("curve", "2"));
}
