//! Day and night (732): a designation of the game's, which a permanent with daybound or
//! nightbound brings in and which the active player's spells change from turn to turn.

use riffle_engine::Game;

/// Whether the game is as day and night require, after making it so: with neither, a
/// daybound permanent makes it day, and a nightbound one, when no daybound one is on the
/// battlefield, night (702.145d, 702.145g); then a daybound permanent face up at night,
/// or a nightbound one at day, transforms (702.145c, 702.145f). Returns whether anything
/// changed.
pub(crate) fn check(game: &mut Game) -> bool {
    let bound = |game: &Game, word: &str| {
        let objects = &game.derived().objects;
        game.battlefield
            .iter()
            .any(|id| objects[id].has_keyword(word))
    };
    let mut changed = false;
    if game.day.is_none() {
        let begins = if bound(game, "daybound") {
            Some(true)
        } else {
            bound(game, "nightbound").then_some(false)
        };
        if begins.is_some() {
            game.set_day(begins);
            changed = true;
        }
    }
    changed | turn(game)
}

/// Transform each permanent that shows the face the time of day does not allow.
fn turn(game: &mut Game) -> bool {
    let Some(day) = game.day else {
        return false;
    };
    let wrong = if day { "nightbound" } else { "daybound" };
    let turning: Vec<_> = game
        .battlefield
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
/// player cast no spells in it, and night becomes day when they cast two or more.
pub(crate) fn untap(game: &mut Game) {
    let Some(day) = game.day else {
        return;
    };
    // The player whose turn came before is the one whose turn began most recently but
    // for the active player's.
    let others = (0..game.players.len()).filter(|seat| *seat != game.active);
    let Some(previous) = others.max_by_key(|seat| game.players[*seat].turn_began) else {
        return;
    };
    let cast = game.history.iter().filter(|happened| {
        happened.turn + 1 == game.turn
            && happened.player == previous
            && matches!(happened.what, riffle_engine::What::Cast(_))
    });
    let spells = cast.count();
    let now = if day { spells > 0 } else { spells >= 2 };
    if now != day {
        game.set_day(Some(now));
        turn(game);
    }
}
