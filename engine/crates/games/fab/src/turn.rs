//! How a game starts, and the start, action, and end phases of a turn.

use riffle_engine::language::Duration;
use riffle_engine::{
    Asked, Choice, Chooser, Decision, Event, Game, Move, PlayerId, Priority, RESOLUTION_LIMIT, Zone,
};

use crate::{combat, intellect};

/// The phases of a turn, in order. Players get priority only in the action phase, which
/// holds the steps of combat while the combat chain is open.
pub const PHASES: [&str; 3] = ["start", "action", "end"];

/// The start-of-game procedure, once the heroes and the weapons and equipment are in the
/// arena: each player shuffles their deck and draws up to their hero's intellect. Nothing
/// is mulliganed.
pub fn start(game: &mut Game, chooser: &mut dyn Chooser) {
    for player in 0..game.players().len() {
        game.shuffle_library(player);
    }
    resolve_all(game, chooser);
    for player in 0..game.players().len() {
        draw_up(game, player, chooser);
    }
}

/// A player draws until the cards in their hand are as many as their hero's intellect, or
/// their deck is empty.
fn draw_up(game: &mut Game, player: PlayerId, chooser: &mut dyn Chooser) {
    let wanted = intellect(game, player);
    while game.player(player).hand.len() < wanted && !game.player(player).library.is_empty() {
        game.draw(player, chooser);
    }
}

/// Resolve everything on the stack, and perform the game state actions, as if every player
/// passed in a row each time, as the rules do where no player gets priority.
pub fn resolve_all(game: &mut Game, chooser: &mut dyn Chooser) {
    for _ in 0..RESOLUTION_LIMIT {
        game.settle(chooser);
        if game.over() || game.stack().is_empty() {
            return;
        }
        (game.rules.resolve)(game, chooser);
    }
    game.draw_game();
}

/// Play the turn-player's turn: the start phase, the action phase with its combats, and
/// the end phase.
pub fn turn(game: &mut Game, chooser: &mut dyn Chooser) {
    let active = game.active;
    game.set_turn(active, game.turn + 1);
    let began = game.tick();
    game.player_mut(active).turn_began = began;
    game.end_effects(|effect| {
        effect.duration == Duration::UntilYourNextTurn && effect.controller == active
    });
    for id in game.battlefield().to_vec() {
        game.set_used(id, false);
    }
    game.begin("start", chooser);
    resolve_all(game, chooser);
    if game.over() {
        return;
    }
    game.begin("action", chooser);
    game.player_mut(active).actions = 1;
    action_phase(game, chooser, None);
    if !game.over() {
        end_phase(game, chooser);
    }
}

/// The action phase from where it stands: players get priority, and each time every player
/// passes with the stack empty the combat goes on to its next step, until the combat chain
/// is closed and every player passes. `holder` is the player who has priority and the
/// number who have passed before them, for a game played on from a copy.
fn action_phase(game: &mut Game, chooser: &mut dyn Chooser, holder: Option<Priority>) {
    let mut holder = holder;
    while !game.over() {
        match holder.take() {
            Some(at) => game.priority_from(at, chooser),
            None => game.run_priority(chooser),
        }
        if game.over() || !combat::advance(game, chooser) {
            return;
        }
    }
}

/// The end phase: what triggers at its beginning resolves, then the end-of-turn
/// procedure. Every ally's life total is reset to its base life, the turn-player may put a
/// card from hand into an empty arsenal, each player
/// puts the cards they pitched on the bottom of their deck in the order they choose, the
/// turn-player's permanents untap, every player loses their action and resource points,
/// and the turn-player draws up to their hero's intellect, every player doing so on the
/// first turn. Then what lasts until the end of the turn ends.
pub fn end_phase(game: &mut Game, chooser: &mut dyn Chooser) {
    let active = game.active;
    game.begin("end", chooser);
    resolve_all(game, chooser);
    let allies: Vec<_> = game
        .battlefield()
        .iter()
        .copied()
        .filter(|id| crate::rules::living(game, *id))
        .collect();
    for ally in allies {
        game.set_damage(ally, 0, false);
    }
    if game.player(active).cards(crate::arsenal()).is_empty() {
        let mut options = vec![Choice::No];
        options.extend(game.player(active).hand.iter().copied().map(Choice::Object));
        if let Some(Choice::Object(card)) = game.ask(chooser, active, Asked::Arsenal, options) {
            game.move_to(card, crate::arsenal(), chooser);
        }
        resolve_all(game, chooser);
    }
    for player in game.players_in_order() {
        while !game.player(player).cards(crate::pitch()).is_empty() {
            let pitched = game.player(player).cards(crate::pitch()).iter().copied();
            let options = pitched.map(Choice::Object).collect();
            if let Some(Choice::Object(card)) = game.ask(chooser, player, Asked::Bottom, options) {
                let to_bottom = Move {
                    bottom: true,
                    ..Move::to(card, Zone::LIBRARY)
                };
                game.perform(Event::Move(to_bottom), chooser);
            }
        }
    }
    resolve_all(game, chooser);
    for object in crate::rules::controlled(game, active) {
        game.happens(Event::Untap { object }, chooser);
    }
    resolve_all(game, chooser);
    for player in 0..game.players().len() {
        game.player_mut(player).actions = 0;
    }
    game.empty_mana();
    let drawing = if game.turn == 1 {
        game.players_in_order()
    } else {
        vec![active]
    };
    for player in drawing {
        draw_up(game, player, chooser);
    }
    resolve_all(game, chooser);
    game.end_effects(|effect| effect.duration == Duration::EndOfTurn);
    game.shields.clear();
    game.delayed.retain(|delayed| !delayed.this_turn);
}

/// Play a game whose start-of-game procedure is done until it is over or `turns` turns
/// have begun, the players taking turns in order.
pub fn play(game: &mut Game, chooser: &mut dyn Chooser, turns: u32) {
    while !game.over() && game.turns_played < turns {
        turn(game, chooser);
        game.set_turn(game.next_player(game.active), game.turn);
    }
}

/// Whether a game asked this decision can be copied and played on from it with
/// [`resume`]: a decision at priority, which is always in the action phase.
pub fn resumable(game: &Game, decision: &Decision) -> bool {
    decision.asked == Asked::Priority
        && (game.step == "action" || combat::STEPS.contains(&game.step))
}

/// Play on a copy of a game from a decision at priority that [`resumable`] allows: the
/// players' priority goes on from where it was, then the rest of the action phase and the
/// turn, then turns in order until the game is over or `turns` turns have begun.
pub fn resume(game: &mut Game, chooser: &mut dyn Chooser, turns: u32) {
    let holder = game.priority;
    action_phase(game, chooser, Some(holder));
    if !game.over() {
        end_phase(game, chooser);
    }
    game.set_turn(game.next_player(game.active), game.turn);
    play(game, chooser, turns);
}
