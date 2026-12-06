//! Flesh and Blood for Riffle's rules engine.
//!
//! This crate is the part of the rules that is Flesh and Blood's own: the start of the
//! game, the start, action, and end phases, the combat chain, action points, go again, the
//! hero's life and intellect, the arsenal, equipment and weapons, and the formats' deck
//! rules. Pitching for resources, priority, the stack, and what a card does are the
//! engine's, as they are for every game.
//!
//! The engine's names are Magic's where the two games share a thing: the deck is the
//! library, the arena is the battlefield, a hero's life is its player's, the banished zone
//! is exile, and resource points are colourless mana. The combat chain is in the arena, so
//! a chain link's attack and its defending cards are on the battlefield, attacking and
//! blocking, until the chain closes.
//!
//! The rules it plays, and the ones it does not, are listed by section in
//! `engine/README.md`.

#![forbid(unsafe_code)]

pub mod combat;
pub mod deck;
mod goldfish;
mod pilot;
mod rules;
pub mod scenario;
mod turn;

use std::collections::BTreeMap;
use std::sync::Arc;

use riffle_engine::language::{Behaviour, Source, Zone};
use riffle_engine::rng::Stream;
use riffle_engine::{Asks, Game, ObjectId, PlayerId, Rules};

pub use goldfish::{goldfish, goldfish_game, play_out};
pub use pilot::Strike;
pub use turn::{PHASES, end_phase, play, resolve_all, resumable, resume, start, turn};

/// The game's code, as lists and releases name it.
pub const GAME: &str = "fab";
/// Where Flesh and Blood's behaviours come from: no parser reads its rules text yet.
pub const BEHAVIOURS: Source = Source::HandWritten;

/// What the engine needs from Flesh and Blood's rules.
pub static RULES: Rules = Rules {
    game: GAME,
    deal,
    goldfish: goldfish_game,
    start,
    play,
    play_out,
    state_based_actions: rules::state_based,
    intrinsic: |_| Vec::new(),
    keywords: |_, _| {},
    // An action is taken in the action phase with the combat chain closed, or in the
    // Resolution Step of combat.
    main_phase: |game| matches!(game.step, "action" | "resolution"),
    timely: rules::timely,
    actions: rules::actions,
    allows: |_, asks| !matches!(asks, Asks::Attach { .. }),
    damage: rules::damage,
    defending: |_, attacked| attacked.player(),
    enters: |_, _| {},
    permanent: rules::permanent,
    resolve: combat::resolve,
    hands: &[Zone::Hand, Zone::Arsenal],
    land_types: &[],
    resumable,
    resume,
    // Nothing is played face down in Flesh and Blood: a card banished face down is only
    // hidden, and shows its own values to whoever may see it.
    face_down: |_| Arc::default(),
    designation: |_| None,
};

/// What a player brings to a game: a hero, the weapons and equipment the hero starts with,
/// and the deck, its first card on top.
#[derive(Clone, Debug)]
pub struct Deck {
    pub hero: Arc<Behaviour>,
    pub arena: Vec<Arc<Behaviour>>,
    pub cards: Vec<Arc<Behaviour>>,
}

/// A game of Flesh and Blood not yet started: each hero is in the arena with the weapons
/// and equipment its player chose, each player's life is the hero's, and each deck is in
/// the order given, nothing shuffled or drawn.
pub fn new_game(decks: &[Deck], stream: Stream) -> Game {
    let mut game = Game::new(&RULES, decks.len(), 0, stream);
    for (player, deck) in decks.iter().enumerate() {
        seat(
            &mut game,
            player,
            Some(&deck.hero),
            &deck.arena,
            &deck.cards,
        );
    }
    game
}

/// A game not yet started from each player's cards as one list: the first hero is the
/// hero, the weapons and equipment are beside the deck, and the rest is the deck in the
/// order given. A player with no hero loses as the game starts.
pub fn deal(decks: &[Vec<Arc<Behaviour>>], stream: Stream) -> Game {
    let mut game = Game::new(&RULES, decks.len(), 0, stream);
    for (player, cards) in decks.iter().enumerate() {
        let is = |card: &Arc<Behaviour>, kinds: &[&str]| {
            card.types.iter().any(|kind| kinds.contains(&kind.as_str()))
        };
        let hero = cards.iter().find(|card| is(card, &["hero"]));
        let arena: Vec<_> = cards
            .iter()
            .filter(|card| is(card, &["weapon", "equipment"]))
            .cloned()
            .collect();
        let deck: Vec<_> = cards
            .iter()
            .filter(|card| !is(card, &["hero", "weapon", "equipment"]))
            .cloned()
            .collect();
        seat(&mut game, player, hero, &arena, &deck);
    }
    game
}

/// Put a player's hero, arena-cards, and deck in their zones, the player's life being the
/// hero's.
fn seat(
    game: &mut Game,
    player: PlayerId,
    hero: Option<&Arc<Behaviour>>,
    arena: &[Arc<Behaviour>],
    cards: &[Arc<Behaviour>],
) {
    if let Some(hero) = hero {
        let life = hero.life.unwrap_or(0);
        game.players[player].life = i32::try_from(life).unwrap_or(i32::MAX);
        game.add_card(player, Arc::clone(hero), Zone::Battlefield);
    }
    for card in equipped(arena) {
        game.add_card(player, card, Zone::Battlefield);
    }
    for card in cards.iter().rev() {
        game.add_card(player, Arc::clone(card), Zone::Library);
    }
}

/// The equipment zones and the number of weapon zones an arena-card fills: a head, chest,
/// arms, or legs equipment one zone of its kind, an off-hand or quiver one weapon zone, a
/// one-handed weapon one, and a two-handed weapon both. A card that fills no zone, such as
/// an aura, goes to the permanent zone, which holds any number.
fn fills(card: &Behaviour) -> Option<(&'static str, usize)> {
    let has = |subtype: &str| card.subtypes.iter().any(|held| held == subtype);
    let slot = EQUIPMENT_ZONES.into_iter().find(|zone| has(zone));
    match slot {
        Some(zone) if card.types.iter().any(|kind| kind == "equipment") => Some((zone, 1)),
        _ if has("2h") => Some(("weapon", 2)),
        _ if card.types.iter().any(|kind| kind == "weapon") || has("off-hand") || has("quiver") => {
            Some(("weapon", 1))
        }
        _ => None,
    }
}

/// The zones of a player that hold one equipment each.
const EQUIPMENT_ZONES: [&str; 4] = ["head", "chest", "arms", "legs"];
/// The weapon zones each player has.
const WEAPON_ZONES: usize = 2;

/// The arena-cards a player starts with, in the order chosen: each fills an empty zone
/// it can be equipped to, and one that finds none is left in the inventory.
pub fn equipped(arena: &[Arc<Behaviour>]) -> Vec<Arc<Behaviour>> {
    let mut full: BTreeMap<&str, usize> = BTreeMap::new();
    let mut kept = Vec::new();
    for card in arena {
        let fits = match fills(card) {
            Some((zone, needs)) => {
                let room = if zone == "weapon" { WEAPON_ZONES } else { 1 };
                let used = full.entry(zone).or_default();
                let fits = *used + needs <= room;
                if fits {
                    *used += needs;
                }
                fits
            }
            None => true,
        };
        if fits {
            kept.push(Arc::clone(card));
        }
    }
    kept
}

/// A player's hero: the hero card they own in the arena.
pub fn hero(game: &Game, player: PlayerId) -> Option<ObjectId> {
    let theirs = |id: &&ObjectId| {
        game.object(**id).is_some_and(|object| {
            object.owner == player && object.printed.types.iter().any(|kind| kind == "hero")
        })
    };
    game.battlefield.iter().find(theirs).copied()
}

/// The number of cards a player's hand is drawn up to: the hero's intellect.
pub fn intellect(game: &Game, player: PlayerId) -> usize {
    let printed = hero(game, player)
        .and_then(|id| game.object(id))
        .and_then(|object| object.printed.intellect);
    printed.unwrap_or(0) as usize
}
