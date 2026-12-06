//! What the engine asks of Flesh and Blood's rules: when a card may be played, what it
//! costs in action points, what stays in the arena, what damage does, and when a player
//! loses.

use riffle_engine::language::{Ability, Cost};
use riffle_engine::{Chars, Chooser, Game, ObjectId, PlayerId, Target, What};

use crate::{combat, hero};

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
    if chars.is("instant") || chars.has_keyword(AS_AN_INSTANT) {
        return true;
    }
    if chars.is("action") {
        let attack = chars.subtypes.contains("attack");
        return game.own_time(player) && (game.step == "action" || attack);
    }
    let reacting = game.step == "reaction";
    let attack = combat::attack(game);
    if chars.is("attack reaction") {
        let held = attack.and_then(|id| game.chars(id));
        return reacting && held.is_some_and(|attack| attack.controller == player);
    }
    if chars.is("defense reaction") {
        let defends = combat::defender(game) == Some(player);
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
        None => u32::from(chars.is("action") && !chars.has_keyword(AS_AN_INSTANT)),
        Some(Ability::Activated { sorcery, .. }) => u32::from(*sorcery),
        Some(_) => 0,
    }
}

/// The card types whose cards are permanents.
const PERMANENT_TYPES: [&str; 4] = ["equipment", "weapon", "hero", "token"];
/// The subtypes that make an action or an instant a permanent once it resolves.
const PERMANENT_SUBTYPES: [&str; 4] = ["aura", "item", "ally", "landmark"];

/// Whether a card that resolves enters the arena as a permanent.
pub(crate) fn permanent(chars: &Chars) -> bool {
    PERMANENT_TYPES.iter().any(|kind| chars.is(kind))
        || PERMANENT_SUBTYPES
            .iter()
            .any(|subtype| chars.subtypes.contains(*subtype))
}

/// Damage dealt to a hero is lost from its player's life, which is never below zero. No
/// other object has life here. Before arcane damage is dealt, its player may pay for each
/// arcane barrier they control, one after another, to prevent as much of it.
pub(crate) fn damage(
    game: &mut Game,
    chooser: &mut dyn Chooser,
    _: ObjectId,
    to: Target,
    amount: u32,
    _: bool,
    arcane: bool,
) {
    let Target::Player(player) = to else {
        return;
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
                mana: Some(format!("{{{most}}}")),
                ..Cost::default()
            };
            if game.offer(player, barrier, &cost, "arcane barrier", chooser) {
                amount = amount.saturating_sub(most);
            }
        }
    }
    if amount > 0 {
        game.lose_life(player, amount);
        let life = &mut game.players[player].life;
        *life = (*life).max(0);
        game.note(player, What::Damaged(amount));
    }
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
    game.battlefield.iter().filter(held).copied().collect()
}

/// The game state actions: a player whose hero's life is gone, or who has no hero, loses;
/// when every remaining player would, the game is a draw. Returns whether anything was
/// done.
pub(crate) fn state_based(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let losing: Vec<PlayerId> = (0..game.players.len())
        .filter(|seat| {
            let player = &game.players[*seat];
            !player.lost && (player.life <= 0 || hero(game, *seat).is_none())
        })
        .collect();
    game.lose(&losing, chooser);
    !losing.is_empty() && !game.drawn
}
