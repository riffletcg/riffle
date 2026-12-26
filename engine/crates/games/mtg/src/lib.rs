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
mod goldfish;
mod keywords;
mod partner;
mod pilot;
pub mod scenario;
mod state;
mod state_based;
mod turn;

use std::sync::Arc;

use riffle_engine::environment::{Encoding, Places};
use riffle_engine::language::{
    Ability, Amount, Behaviour, Cost, Effect, Selector, Source, Trigger, Zone,
};
use riffle_engine::mana::{KINDS, Resources, Symbols};
use riffle_engine::rng::Stream;
use riffle_engine::{
    Chars, Commanded, Commanders, Game, Hand, Interactions, ObjectId, Played, PlayerId, Role,
    Rules, Section, Zones,
};

use crate::state::State;

pub use goldfish::{goldfish, play_out};
pub use pilot::Curve;
use riffle_engine::word;
use riffle_engine::words;
pub use state_based::{COMMANDER_DAMAGE, POISON};
pub use turn::{
    STEPS, cleanup, play, restart, resumable, resume, start, turn, turn_based, turn_until,
};

/// The game's code, as lists and releases name it.
pub const GAME: &str = "mtg";
/// Where Magic's behaviours come from: a parser over rules text is their main source, and
/// a hand-written behaviour is for what the parser cannot do.
pub const BEHAVIOURS: Source = Source::Parsed;
pub const STARTING_LIFE: i32 = 20;
/// The life a player starts a Commander game with.
pub const COMMANDER_LIFE: i32 = 40;
pub const HAND_SIZE: u32 = 7;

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
        chars.is(word!("instant")) || chars.has_keyword(word!("flash")) || game.own_time(player)
    },
    actions: |_, _| 0,
    permanent: |chars| words!(PERMANENT_TYPES).iter().any(|kind| chars.is(*kind)),
    resolve: |game, chooser| {
        game.resolve_top(chooser);
        true
    },
    resumable,
    resume,
    face_down: keywords::face_down,
    designation: keywords::designation,
    zones: Zones::new(
        &[
            ("library", "library"),
            ("hand", "hand"),
            ("battlefield", "battlefield"),
            ("graveyard", "graveyard"),
            ("exile", "exile"),
            ("stack", "stack"),
            ("command", "command"),
            ("sideboard", "sideboard"),
        ],
        &["hand"],
        &[],
    ),
    resources: Resources {
        kinds: &KINDS,
        given_up: None,
    },
    interactions: Interactions {
        replacements_by_kind: false,
        removals_first: false,
    },
    extension: State::dealt,
};

/// Magic as everything beside its rules reads it.
pub static PLAYED: Played = Played {
    rules: &RULES,
    pilots: &[Curve::KNOWN],
    sections: &[
        Section {
            name: "commander",
            role: Role::Commander(Commanders {
                deal: new_commander_game,
                together: partner::together,
                most: partner::MOST,
            }),
        },
        Section {
            name: "sideboard",
            role: Role::Outside,
        },
        Section {
            name: "companion",
            role: Role::Outside,
        },
    ],
    outcomes: &["damage", "cast", "lands"],
    hand: Hand::Dealt(HAND_SIZE),
    mulligan: true,
    encoding: Some(&ENCODING),
    legal: None,
};

/// How a learner observes a seat of Magic. The places kept for each zone hold what a
/// four-player game commonly reaches, and the actions are more than a decision commonly
/// offers.
pub const ENCODING: Encoding = Encoding {
    game: GAME,
    version: "1.0.0",
    steps: &[&STEPS],
    places: Places {
        hand: 16,
        graveyard: 48,
        pitch: 0,
        arsenal: 0,
        battlefield: 96,
        stack: 16,
        exile: 32,
    },
    actions: 128,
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
        static SIEGE: Arc<Ability> = Arc::new(siege());
    }
    if chars.is(word!("battle")) && chars.is_a(word!("siege")) {
        return SIEGE.with(|siege| vec![Arc::clone(siege)]);
    }
    if !chars.is(word!("land")) {
        return Vec::new();
    }
    let basics = words!(BASIC.iter().map(|(subtype, _)| subtype).collect::<Vec<_>>());
    TAPS.with(|taps| {
        let held = basics
            .iter()
            .zip(taps)
            .filter(|(subtype, _)| chars.is_a(**subtype));
        held.map(|(_, ability)| Arc::clone(ability)).collect()
    })
}

/// A Siege's ability: when its last defense counter is removed, exile it, and its
/// controller may cast it transformed without paying its mana cost.
fn siege() -> Ability {
    let when = Trigger::CountersRemoved {
        what: Selector::This,
        counter: Some(word!("defense")),
        last: true,
    };
    let cast = Effect::CastFree {
        what: Selector::This,
        back: true,
    };
    let may = Effect::May {
        effects: vec![cast],
    };
    Ability::triggered(when, vec![Effect::exile(Selector::This), may])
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
            mana: Symbols::new(mana).expect("a basic land type's mana reads"),
            times: Amount::Fixed(1),
        }],
        zone: Zone::BATTLEFIELD,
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
            game.add_card(player, Arc::clone(card), Zone::LIBRARY);
        }
    }
    game
}

/// A Commander game not yet started: each player's commanders are in the command zone, the
/// rest of the deck is the library, and each player has 40 life.
pub fn new_commander_game(decks: &[Commanded], stream: Stream) -> Game {
    let mut game = Game::new(&RULES, decks.len(), COMMANDER_LIFE, stream);
    for (player, (commanders, deck)) in decks.iter().enumerate() {
        for commander in commanders {
            let id = game.add_card(player, Arc::clone(commander), Zone::COMMAND);
            let card = game.object(id).and_then(|object| object.card);
            if let Some(card) = card {
                State::of_mut(&mut game).add_commander(card);
            }
        }
        for card in deck.iter().rev() {
            game.add_card(player, Arc::clone(card), Zone::LIBRARY);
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
    game.battlefield().iter().copied().filter(held).collect()
}
