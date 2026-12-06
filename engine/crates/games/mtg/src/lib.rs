//! Magic: The Gathering for Riffle's rules engine.
//!
//! This crate is the part of the rules that is Magic's own: how a game starts, the
//! mulligan, the steps of a turn, combat, and the state-based actions. What a card does is
//! not here: that is the card's behaviour, which the engine interprets.
//!
//! The rules it plays, and the ones it does not, are listed by section in
//! `engine/README.md`.

#![forbid(unsafe_code)]

pub mod combat;
mod day;
pub mod environment;
mod goldfish;
mod keywords;
mod pilot;
pub mod scenario;
mod state_based;
mod turn;

use std::sync::Arc;

use riffle_engine::language::{Ability, Amount, Behaviour, Cost, Effect, Source, Zone};
use riffle_engine::rng::Stream;
use riffle_engine::{Chars, Game, ObjectId, PlayerId, Rules};

pub use riffle_engine::policy;

pub use goldfish::{goldfish, play_out};
pub use pilot::Curve;
pub use riffle_engine::goldfish::{Outcome, PILOT, Setup, first_turn};
pub use riffle_engine::library::{Built, Code, Environment, Library, Manifest, Platform};
pub use state_based::{COMMANDER_DAMAGE, POISON};
pub use turn::{STEPS, cleanup, play, resumable, resume, start, turn, turn_based, turn_until};

/// The game's code, as lists and releases name it.
pub const GAME: &str = "mtg";
/// Where Magic's behaviours come from: a parser over rules text is their main source, and
/// a hand-written behaviour is for what the parser cannot do.
pub const BEHAVIOURS: Source = Source::Parsed;
pub const STARTING_LIFE: i32 = 20;
/// The life a player starts a Commander game with.
pub const COMMANDER_LIFE: i32 = 40;
pub const HAND_SIZE: usize = 7;

/// What the engine needs from Magic's rules.
pub static RULES: Rules = Rules {
    game: GAME,
    deal: new_game,
    goldfish: |deck, stream| new_game(&[deck.to_vec(), Vec::new()], stream),
    start,
    play,
    play_out,
    state_based_actions: state_based::check,
    intrinsic,
    keywords: keywords::expand,
    allows: keywords::allows,
    damage: keywords::damage,
    defending: combat::defending,
    enters: keywords::enters,
    main_phase: |game| matches!(game.step, "precombat_main" | "postcombat_main"),
    timely: |game, player, chars| {
        chars.is("instant") || chars.has_keyword("flash") || game.own_time(player)
    },
    actions: |_, _| 0,
    permanent: |chars| PERMANENT_TYPES.iter().any(|kind| chars.is(kind)),
    resolve: |game, chooser| {
        game.resolve_top(chooser);
        true
    },
    hands: &[Zone::Hand],
    resumable,
    resume,
    face_down: keywords::face_down,
    designation: keywords::designation,
    land_types: &[
        "plains",
        "island",
        "swamp",
        "mountain",
        "forest",
        "cave",
        "desert",
        "gate",
        "lair",
        "locus",
        "mine",
        "power-plant",
        "sphere",
        "tower",
        "town",
        "urza's",
    ],
};

/// The types whose spells stay on the battlefield when they resolve.
const PERMANENT_TYPES: [&str; 6] = [
    "artifact",
    "battle",
    "creature",
    "enchantment",
    "land",
    "planeswalker",
];

/// The basic land types and the mana each taps for.
const BASIC: [(&str, &str); 5] = [
    ("plains", "{W}"),
    ("island", "{U}"),
    ("swamp", "{B}"),
    ("mountain", "{R}"),
    ("forest", "{G}"),
];

/// The abilities an object has from its types alone: the mana ability a land has for each
/// basic land type it has, and a Siege's (310.12b): when its last defense counter is
/// removed, it is exiled, and its controller may cast it transformed without paying its
/// mana cost.
fn intrinsic(chars: &Chars) -> Vec<Arc<Ability>> {
    // Each thread has its own, so that threads playing games side by side do not wait on
    // one another to count references to them.
    thread_local! {
        static TAPS: Vec<Arc<Ability>> = BASIC.iter().map(|basic| Arc::new(tap_for(basic.1))).collect();
        static SIEGE: Arc<Ability> = Arc::new(serde_json::from_value(serde_json::json!({
            "kind": "triggered",
            "when": {"counters_removed": {"what": "this", "counter": "defense", "last": true}},
            "effects": [
                {"exile": {"what": "this"}},
                {"may": {"effects": [{"cast_free": {"what": "this", "back": true}}]}},
            ],
        })).expect("a Siege's ability reads"));
    }
    if chars.is("battle") && chars.subtypes.contains("siege") {
        return SIEGE.with(|siege| vec![Arc::clone(siege)]);
    }
    if !chars.is("land") {
        return Vec::new();
    }
    TAPS.with(|taps| {
        let held = BASIC
            .iter()
            .zip(taps)
            .filter(|((subtype, _), _)| chars.subtypes.contains(*subtype));
        held.map(|(_, ability)| Arc::clone(ability)).collect()
    })
}

/// "{T}: Add" the mana.
fn tap_for(mana: &str) -> Ability {
    Ability::Activated {
        cost: Cost {
            tap: true,
            ..Cost::default()
        },
        targets: Vec::new(),
        effects: vec![Effect::AddMana {
            mana: mana.to_owned(),
            times: Amount::Fixed(1),
        }],
        zone: Zone::Battlefield,
        sorcery: false,
        once_per_turn: false,
        condition: None,
        special: false,
    }
}

/// A game of Magic not yet started: each player's deck is their library, in the order
/// given, and nothing has been shuffled or drawn.
pub fn new_game(decks: &[Vec<Arc<Behaviour>>], stream: Stream) -> Game {
    let mut game = Game::new(&RULES, decks.len(), STARTING_LIFE, stream);
    for (player, deck) in decks.iter().enumerate() {
        // The first card listed is the top of the library, which is the end of its list.
        for card in deck.iter().rev() {
            game.add_card(player, Arc::clone(card), Zone::Library);
        }
    }
    game
}

/// A Commander game not yet started: each player's commander is in the command zone, the
/// rest of the deck is the library, and each player has 40 life.
pub fn new_commander_game(decks: &[(Arc<Behaviour>, Vec<Arc<Behaviour>>)], stream: Stream) -> Game {
    let mut game = Game::new(&RULES, decks.len(), COMMANDER_LIFE, stream);
    for (player, (commander, deck)) in decks.iter().enumerate() {
        let id = game.add_card(player, Arc::clone(commander), Zone::Command);
        let card = game.object(id).and_then(|object| object.card);
        game.commanders.extend(card.map(|card| (card, 0)));
        for card in deck.iter().rev() {
            game.add_card(player, Arc::clone(card), Zone::Library);
        }
    }
    game
}

/// The permanents a player controls.
pub(crate) fn controlled(game: &Game, player: PlayerId) -> Vec<ObjectId> {
    let held = |id: &ObjectId| {
        game.derived()
            .objects
            .get(id)
            .is_some_and(|chars| chars.controller == player)
    };
    game.battlefield.iter().copied().filter(held).collect()
}
