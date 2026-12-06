//! How a game starts, the steps of a turn, and the turn-based actions of each step.

use riffle_engine::language::Duration;
use riffle_engine::{
    Asked, Choice, Chooser, Ctx, Decision, Event, Game, Move, ObjectId, Permit, PlayerId,
    RESOLUTION_LIMIT, Target, What, Zone,
};

use crate::keywords::{COMPANION, qualities};
use crate::{HAND_SIZE, combat, controlled, state_based};

/// The steps of a turn, in order. Declaring blockers and combat damage are skipped when
/// nothing attacks, and there are two combat damage steps when a creature in combat has
/// first strike or double strike.
pub const STEPS: [&str; 12] = [
    "untap",
    "upkeep",
    "draw",
    "precombat_main",
    "beginning_of_combat",
    "declare_attackers",
    "declare_blockers",
    "combat_damage",
    "end_of_combat",
    "postcombat_main",
    "end",
    "cleanup",
];

/// Start a game: each player shuffles, draws an opening hand, and takes mulligans.
///
/// A mulligan shuffles the hand into the library and draws a full hand again; the player
/// who keeps puts one card on the bottom of the library for each mulligan taken. The cards
/// are put on the bottom when the hand is kept, which comes to the same hands as putting
/// them there after each new draw.
pub fn start(game: &mut Game, chooser: &mut dyn Chooser) {
    for player in 0..game.players.len() {
        reveal_companion(game, player, chooser);
    }
    for player in 0..game.players.len() {
        game.shuffle_library(player);
        draw_hand(game, player, chooser);
        let again = |game: &Game, chooser: &mut dyn Chooser| {
            let options = vec![Choice::Keep, Choice::Mulligan];
            let more = (game.players[player].mulligans as usize) < HAND_SIZE;
            more && game.ask(chooser, player, Asked::Mulligan, options) == Some(Choice::Mulligan)
        };
        while again(game, chooser) {
            let hand = game.players[player].hand.iter();
            let moves = hand.map(|card| Move::to(*card, Zone::Library)).collect();
            game.perform_all(moves, chooser);
            game.shuffle_library(player);
            game.players[player].mulligans += 1;
            draw_hand(game, player, chooser);
        }
        for _ in 0..game.players[player].mulligans {
            let hand = game.players[player]
                .hand
                .iter()
                .copied()
                .map(Choice::Object)
                .collect();
            if let Some(Choice::Object(card)) = game.ask(chooser, player, Asked::Bottom, hand) {
                let to_bottom = Move {
                    bottom: true,
                    ..Move::to(card, Zone::Library)
                };
                game.perform(Event::Move(to_bottom), chooser);
            }
        }
        game.note(player, What::Kept(game.players[player].mulligans));
    }
}

/// The player may reveal a companion before the game begins: a card in the sideboard whose
/// condition every card of the starting deck meets, which may later be put into the hand
/// (103.2c, 702.139a).
fn reveal_companion(game: &mut Game, player: PlayerId, chooser: &mut dyn Chooser) {
    let deck = &game.players[player].library;
    let look = game.look();
    let meets = |card: &ObjectId| {
        game.chars(*card).is_some_and(|chars| {
            let ctx = Ctx::of(*card, player);
            chars.has_keyword(COMPANION)
                && qualities(&chars, COMPANION).all(|condition| {
                    deck.iter()
                        .all(|other| look.matches(&ctx, condition, *other))
                })
        })
    };
    let sideboard = game.players[player].sideboard.iter();
    let mut options: Vec<Choice> = sideboard
        .filter(|card| meets(card))
        .map(|card| Choice::Object(*card))
        .collect();
    if !options.is_empty() {
        options.push(Choice::No);
    }
    let revealed = match game.ask(chooser, player, Asked::Choose, options) {
        Some(Choice::Object(card)) => game.object_mut(card),
        _ => None,
    };
    if let Some(object) = revealed {
        object.permit = Some(Permit {
            way: Some(COMPANION.to_owned()),
            turn: 0,
        });
    }
}

fn draw_hand(game: &mut Game, player: PlayerId, chooser: &mut dyn Chooser) {
    for _ in 0..HAND_SIZE.min(game.players[player].library.len()) {
        game.draw(player, chooser);
    }
}

/// The turn-based actions of a step, done as the step begins and before any player gets
/// priority. A step with none does nothing here.
pub fn turn_based(game: &mut Game, step: &str, chooser: &mut dyn Chooser) {
    let active = game.active;
    match step {
        // The active player's permanents untap, each unless an effect keeps it tapped.
        "untap" => {
            crate::day::untap(game);
            for object in controlled(game, active) {
                game.happens(Event::Untap { object }, chooser);
            }
        }
        "draw" => game.draw(active, chooser),
        // Each Saga the active player controls gets a lore counter.
        "precombat_main" => {
            for id in controlled(game, active) {
                if game.derived().objects[&id].subtypes.contains("saga") {
                    let event = Event::Counters {
                        on: Target::Object(id),
                        kind: "lore".to_owned(),
                        count: 1,
                    };
                    game.perform(event, chooser);
                }
            }
        }
        "declare_attackers" => combat::declare_attackers(game, chooser),
        "declare_blockers" => combat::declare_blockers(game, chooser),
        "combat_damage" => combat::combat_damage(game, chooser),
        "cleanup" => clean_up(game, chooser),
        _ => {}
    }
}

/// Begin a step, do its turn-based actions, and give the players priority in it. A step
/// an effect skips does not happen.
fn step(game: &mut Game, name: &'static str, chooser: &mut dyn Chooser) {
    if game.begin(name, chooser) {
        turn_based(game, name, chooser);
        game.run_priority(chooser);
    }
    game.empty_mana();
}

/// Play the active player's turn. `skip_draw` is for the first turn of the player who
/// goes first.
pub fn turn(game: &mut Game, chooser: &mut dyn Chooser, skip_draw: bool) {
    turn_until(game, chooser, skip_draw, None);
}

/// Play the active player's turn as far as the step named: the turn stops when that step
/// has begun and its turn-based actions are done, before any player gets priority in it.
/// With no step named, the whole turn is played.
pub fn turn_until(
    game: &mut Game,
    chooser: &mut dyn Chooser,
    skip_draw: bool,
    until: Option<&str>,
) {
    let active = game.active;
    game.turn += 1;
    game.players[active].turn_began = game.tick();
    game.players[active].lands_played = 0;
    game.end_effects(|effect| {
        effect.duration == Duration::UntilYourNextTurn && effect.controller == active
    });
    // Goad by the active player ends (701.15a).
    let goaded = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.goaded.contains(&active))
    };
    let ending: Vec<ObjectId> = game.battlefield.iter().copied().filter(goaded).collect();
    for id in ending {
        if let Some(object) = game.object_mut(id) {
            object.goaded.retain(|goader| *goader != active);
        }
    }
    for id in game.battlefield.clone() {
        game.set_used(id, false);
    }
    steps(game, chooser, skip_draw, 0, until);
}

/// Play the steps of the active player's turn from the one at `from` in [`STEPS`], as far
/// as the step named, or to the turn's end.
fn steps(
    game: &mut Game,
    chooser: &mut dyn Chooser,
    skip_draw: bool,
    from: usize,
    until: Option<&str>,
) {
    // A turn whose player has left the game goes on to its end without them.
    for name in &STEPS[from..] {
        let name = *name;
        let playing = !game.over();
        let fought = !combat::attackers(game).is_empty();
        match name {
            _ if !playing => {}
            _ if until == Some(name) => {
                if game.begin(name, chooser) {
                    turn_based(game, name, chooser);
                }
                return;
            }
            // No player gets priority in the untap step.
            "untap" => {
                if game.begin(name, chooser) {
                    turn_based(game, name, chooser);
                }
            }
            "draw" if skip_draw => {
                if game.begin(name, chooser) {
                    game.run_priority(chooser);
                }
                game.empty_mana();
            }
            "declare_blockers" if !fought => {}
            "combat_damage" if !fought => {}
            "combat_damage" => {
                let twice = combat::first_strike_step(game);
                step(game, name, chooser);
                if twice && !game.over() {
                    step(game, name, chooser);
                }
            }
            "end_of_combat" => {
                step(game, name, chooser);
                combat::end_combat(game);
            }
            "cleanup" => cleanup(game, chooser),
            _ => step(game, name, chooser),
        }
    }
}

/// Play a game whose opening hands have been dealt until it is over or the turn limit is
/// reached, the players taking turns in order. With two players, the one who goes first
/// skips the first turn's draw.
pub fn play(game: &mut Game, chooser: &mut dyn Chooser, turns: u32) {
    rounds(game, chooser, turns, game.players.len() == 2);
}

/// Play turns in order until the game is over or `turns` turns have begun; `first` says
/// whether the first of them skips its draw.
fn rounds(game: &mut Game, chooser: &mut dyn Chooser, turns: u32, mut first: bool) {
    while !game.over() && game.turn < turns {
        turn(game, chooser, first);
        first = false;
        game.active = game.next_player(game.active);
    }
}

/// Whether a game asked this decision can be copied and played on from it with
/// [`resume`]: a decision at priority, in any step but a combat damage step after first
/// strike damage, where the state does not say whether a second damage step follows.
pub fn resumable(game: &Game, decision: &Decision) -> bool {
    decision.asked == Asked::Priority
        && STEPS.contains(&game.step)
        && !(game.step == "combat_damage" && game.struck_first)
}

/// Play on a copy of a game from a decision at priority that [`resumable`] allows: the
/// players' priority goes on from where it was, then the rest of the step and the turn,
/// then turns in order until the game is over or `turns` turns have begun.
pub fn resume(game: &mut Game, chooser: &mut dyn Chooser, turns: u32) {
    let (holder, passed) = game.priority;
    let name = game.step;
    game.priority_from(holder, passed, chooser);
    game.empty_mana();
    match name {
        // Priority in a cleanup step is followed by another cleanup step.
        "cleanup" if !game.over() => cleanup(game, chooser),
        "cleanup" => {}
        _ => {
            if name == "end_of_combat" {
                combat::end_combat(game);
            }
            let at = STEPS
                .iter()
                .position(|step| *step == name)
                .unwrap_or(STEPS.len() - 1);
            steps(game, chooser, false, at + 1, None);
        }
    }
    game.active = game.next_player(game.active);
    rounds(game, chooser, turns, false);
}

/// The turn-based actions of the cleanup step: the active player discards down to the
/// hand size, damage wears off, and what lasts until the end of the turn ends.
fn clean_up(game: &mut Game, chooser: &mut dyn Chooser) {
    let active = game.active;
    while game.players[active].hand.len() > HAND_SIZE {
        let hand = game.players[active]
            .hand
            .iter()
            .copied()
            .map(Choice::Object)
            .collect();
        match game.ask(chooser, active, Asked::Discard, hand) {
            Some(Choice::Object(card)) => game.discard(active, card, chooser),
            _ => break,
        };
    }
    for id in game.battlefield.clone() {
        game.set_damage(id, 0, false);
    }
    game.end_effects(|effect| effect.duration == Duration::EndOfTurn);
    game.shields.clear();
    game.delayed.retain(|delayed| !delayed.this_turn);
}

/// The cleanup step. No player gets priority in it unless a state-based action is
/// performed or an ability triggers; then the players get priority, and another cleanup
/// step follows.
pub fn cleanup(game: &mut Game, chooser: &mut dyn Chooser) {
    for _ in 0..RESOLUTION_LIMIT {
        if game.begin("cleanup", chooser) {
            turn_based(game, "cleanup", chooser);
        }
        let acted = state_based::check(game, chooser);
        game.settle(chooser);
        game.empty_mana();
        if game.over() || !(acted || !game.stack.is_empty()) {
            return;
        }
        game.run_priority(chooser);
    }
    game.draw_game();
}
