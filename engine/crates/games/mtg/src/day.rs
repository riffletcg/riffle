//! Day and night (732): a designation of the game's, which a permanent with daybound or
//! nightbound brings in and which the active player's spells change from turn to turn.

use riffle_engine::word;
use riffle_engine::{Extension, Game, What};

use crate::state::State;

/// Whether the game is as day and night require, after making it so: with neither, a
/// daybound permanent makes it day, and a nightbound one, when no daybound one is on the
/// battlefield, night (702.145d, 702.145g); then a daybound permanent face up at night,
/// or a nightbound one at day, transforms (702.145c, 702.145f). Returns whether anything
/// changed.
pub(crate) fn check(game: &mut Game) -> bool {
    let mut changed = false;
    if State::of(game).day().is_none() {
        let objects = &game.derived().objects;
        let abilities = game
            .battlefield()
            .iter()
            .flat_map(|id| objects[id].abilities.iter());
        let (mut day, mut night) = (false, false);
        for keyword in abilities.filter_map(|ability| ability.keyword()) {
            day |= keyword == word!("daybound");
            night |= keyword == word!("nightbound");
        }
        let begins = if day {
            Some(true)
        } else {
            night.then_some(false)
        };
        if begins.is_some() {
            State::of_mut(game).set_time(begins);
            changed = true;
        }
    }
    changed | turn(game)
}

/// Transform each permanent that shows the face the time of day does not allow.
fn turn(game: &mut Game) -> bool {
    let Some(day) = State::of(game).day() else {
        return false;
    };
    let wrong = if day {
        word!("nightbound")
    } else {
        word!("daybound")
    };
    let turning: Vec<_> = game
        .battlefield()
        .iter()
        .copied()
        .filter(|id| game.derived().objects[id].has_keyword(wrong))
        .collect();
    for id in &turning {
        if let Some(object) = game.object_mut(*id) {
            object.transformed = !object.transformed;
        }
    }
    !turning.is_empty()
}

/// The check of the untap step (732.2): day becomes night when the previous turn's active
/// player cast no spells in it, and night becomes day when they cast two or more. The
/// previous turn is the last one to begin before this one, whoever took it.
pub(crate) fn untap(game: &mut Game) {
    let Some(day) = State::of(game).day() else {
        return;
    };
    let mut began =
        game.history.iter().rev().filter(|happened| {
            happened.what == What::TurnBegan && happened.turn < game.turns_played
        });
    let Some(previous) = began
        .next()
        .map(|happened| (happened.turn, happened.player))
    else {
        return;
    };
    let cast = game.history.iter().filter(|happened| {
        (happened.turn, happened.player) == previous && matches!(happened.what, What::Cast(_))
    });
    let spells = cast.count();
    let now = if day { spells > 0 } else { spells >= 2 };
    if now != day {
        State::of_mut(game).set_time(Some(now));
        turn(game);
    }
}
