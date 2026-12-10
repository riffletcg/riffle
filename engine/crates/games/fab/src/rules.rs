//! What the engine asks of Flesh and Blood's rules: when a card may be played, what it
//! costs in action points, what stays in the arena, what damage does, and when a player
//! loses or an ally is cleared.

use riffle_engine::language::{Ability, Behaviour, Cost, Zone};
use riffle_engine::mana::ManaCost;
use riffle_engine::{Chars, Chooser, Game, Move, Object, ObjectId, PlayerId, Target, What};

use crate::{combat, hero};
use riffle_engine::word;
use riffle_engine::words;

/// Whether a card may be played as though it were an instant: it is still an action, but
/// it is played whenever its player has priority and costs no action point.
const AS_AN_INSTANT: &str = "as an instant";

/// Whether a player may now play a card, as far as the time goes.
///
/// An instant, or a card that may be played as though it were one, may be played whenever
/// its player has priority. An action is played by the
/// turn-player with the stack empty, in the action phase with the combat chain closed or,
/// for an attack, in the Resolution Step. An attack reaction is played in the Reaction
/// Step by the player who controls the attack, and a defense reaction there by the player
/// whose hero it attacks, when one more card from hand may defend. Nothing else is played.
pub(crate) fn timely(game: &Game, player: PlayerId, chars: &Chars) -> bool {
    if chars.is(word!("instant")) || chars.has_keyword(word!(AS_AN_INSTANT)) {
        return true;
    }
    if chars.is(word!("action")) {
        let attack = chars.is_a(word!("attack"));
        return game.own_time(player) && (game.step == "action" || attack);
    }
    let reacting = game.step == "reaction";
    let attack = combat::attack(game);
    if chars.is(word!("attack reaction")) {
        let held = attack.and_then(|id| game.chars(id));
        return reacting && held.is_some_and(|attack| attack.controller == player);
    }
    if chars.is(word!("defense reaction")) {
        // A player whose ally is attacked plays no defense reaction (8.2.8d).
        let hero = matches!(combat::target(game), Some(Target::Player(_)));
        let defends = hero && combat::defender(game) == Some(player);
        let hand = combat::Defender {
            hand: true,
            action: false,
        };
        return reacting && defends && attack.is_some_and(|id| combat::room(game, id, hand, &[]));
    }
    false
}

/// The action points playing a card or activating an ability costs: one for an action
/// card not played as an instant, and one for an action ability.
pub(crate) fn actions(chars: &Chars, ability: Option<&Ability>) -> u32 {
    match ability {
        None => u32::from(chars.is(word!("action")) && !chars.has_keyword(word!(AS_AN_INSTANT))),
        Some(Ability::Activated { sorcery, .. }) => u32::from(*sorcery),
        Some(_) => 0,
    }
}

/// The card types whose cards are permanents wherever they are in the arena: hero-cards,
/// arena-cards, and token-cards (1.3.3).
const PERMANENT_TYPES: [&str; 4] = ["equipment", "weapon", "hero", "token"];
/// The subtypes that make a deck-card a permanent once it resolves, but not when it is
/// added to a chain link as a defending card (8.2.4, 8.2.5).
const PERMANENT_SUBTYPES: [&str; 4] = ["aura", "item", "ally", "landmark"];

/// Whether a card that resolves enters the arena as a permanent.
pub(crate) fn permanent(chars: &Chars) -> bool {
    arena_card(chars)
        || words!(PERMANENT_SUBTYPES)
            .iter()
            .any(|subtype| chars.is_a(*subtype))
}

/// Whether a card is a permanent in the arena by its type alone: a hero, an equipment, a
/// weapon, or a token. Only such a card defends from the arena rather than from a hand.
pub(crate) fn arena_card(chars: &Chars) -> bool {
    words!(PERMANENT_TYPES).iter().any(|kind| chars.is(*kind))
}

/// Damage dealt to a hero is lost from its player's life, which is never below zero.
/// Damage dealt to another living-card, an ally, is marked on it and lowers its life total
/// alone, its player not being dealt damage (8.2.8e). Before arcane damage is dealt to a
/// hero, its player may pay for each arcane barrier they control, one after another, to
/// prevent as much of it. A hit by a source an opponent controls removes the hero's marked
/// condition as part of the hit (9.3.3).
pub(crate) fn damage(
    game: &mut Game,
    chooser: &mut dyn Chooser,
    source: ObjectId,
    to: Target,
    amount: u32,
    hit: bool,
    arcane: bool,
) {
    let player = match to {
        Target::Player(player) => player,
        Target::Object(id) => {
            if let Some(object) = game.object(id).filter(|_| living(game, id)) {
                let marked = object.damage.saturating_add(amount);
                game.set_damage(id, marked, false);
            }
            return;
        }
    };
    let mut amount = amount;
    let barriers: Vec<(ObjectId, u32)> = controlled(game, player)
        .into_iter()
        .filter(|_| arcane)
        .filter_map(|id| Some((id, keyword(game, id, "arcane barrier")?)))
        .collect();
    for (barrier, most) in barriers {
        if amount > 0 {
            let cost = Cost {
                mana: Some(ManaCost::generic(most).into()),
                ..Cost::default()
            };
            if game.offer(player, barrier, &cost, "arcane barrier", chooser) {
                amount = amount.saturating_sub(most);
            }
        }
    }
    if amount > 0 {
        game.lose_life(player, amount);
        let life = &mut game.player_mut(player).life;
        *life = (*life).max(0);
        game.note(player, What::Damaged(amount));
        let by_opponent = game
            .chars(source)
            .is_some_and(|chars| chars.controller != player);
        if hit && by_opponent {
            unmark(game, player);
        }
    }
}

/// The counter that stands for a hero's marked condition (9.3): a hero is marked while it
/// has one or more, however many effects marked it (9.3.2a).
const MARKED: &str = "marked";

/// Remove the marked condition from a player's hero.
fn unmark(game: &mut Game, player: PlayerId) {
    let marked = hero(game, player).filter(|id| {
        game.object(*id)
            .is_some_and(|object| object.counters.get(MARKED).is_some_and(|count| *count > 0))
    });
    if let Some(object) = marked.and_then(|id| game.object_mut(id)) {
        object.counters.remove(MARKED);
    }
}

/// The printed values of an object's active face: its back-face once that is active, as a
/// flip-card's is in the arena (9.1.3).
fn face(object: &Object) -> &Behaviour {
    match &object.printed.back {
        Some(back) if object.transformed => back,
        _ => &object.printed,
    }
}

/// Whether a permanent other than a hero is a living-card: one with the life property
/// (2.5.1a), such as an ally.
pub(crate) fn living(game: &Game, id: ObjectId) -> bool {
    game.object(id).is_some_and(|object| {
        let face = face(object);
        object.zone == Zone::BATTLEFIELD
            && face.life.is_some()
            && !face.types.iter().any(|kind| kind == "hero")
    })
}

/// A living-card's life total: its base life less the damage dealt to it, and never below
/// zero (2.5.3a, 2.5.3e).
pub(crate) fn life(game: &Game, id: ObjectId) -> Option<u32> {
    let object = game.object(id)?;
    let base = face(object).life?;
    Some(base.saturating_sub(object.damage))
}

/// The number a keyword of an object's is written with, such as arcane barrier's or
/// piercing's, the numbers of every instance added up; none when it lacks the keyword.
pub(crate) fn keyword(game: &Game, id: ObjectId, word: &str) -> Option<u32> {
    let chars = game.chars(id)?;
    let numbers = chars
        .abilities
        .iter()
        .filter_map(|ability| match &**ability {
            Ability::Keyword {
                keyword, amount, ..
            } if keyword == word => Some(amount.unwrap_or(0)),
            _ => None,
        });
    numbers.reduce(|all, one| all + one)
}

/// The permanents a player controls.
pub(crate) fn controlled(game: &Game, player: PlayerId) -> Vec<ObjectId> {
    let held = |id: &&ObjectId| {
        game.derived()
            .objects
            .get(*id)
            .is_some_and(|chars| chars.controller == player)
    };
    game.battlefield().iter().filter(held).copied().collect()
}

/// The game state actions: a player whose hero's life is gone, or who has no hero, loses;
/// when every remaining player would, the game is a draw; and every other living-card whose
/// life total is zero is cleared to its owner's graveyard (2.5.3f). Returns whether
/// anything was done.
pub(crate) fn state_based(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let losing: Vec<PlayerId> = (0..game.players().len())
        .filter(|seat| {
            let player = game.player(*seat);
            !player.lost && (player.life <= 0 || hero(game, *seat).is_none())
        })
        .collect();
    game.lose(&losing, chooser);
    let dead: Vec<ObjectId> = game
        .battlefield()
        .iter()
        .copied()
        .filter(|id| living(game, *id) && life(game, *id) == Some(0))
        .collect();
    let cleared = dead
        .iter()
        .map(|id| Move::to(*id, Zone::GRAVEYARD))
        .collect();
    game.perform_all(cleared, chooser);
    (!losing.is_empty() && !game.drawn) || !dead.is_empty()
}
