//! The goldfish pilot: a simple, fixed way of playing a deck out with no one to answer.

use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, Target};

/// Plays lands and spells on curve.
///
/// - **Opening hand.** Keep when the lands in the hand are within the bounds for that
///   look; take a mulligan otherwise. A look past the end of the table is kept.
/// - **Letting a card go** (to the bottom after a mulligan, or to discard): a land while
///   the hand holds more than four, otherwise the spell with the highest mana value.
/// - **A turn.** In its own main phases, with nothing on the stack: play a land if it can,
///   then cast the spell with the highest mana value it can pay for, and again until
///   nothing can be cast. It pays mana automatically, pays no optional cost, and
///   activates no ability that is not tapped for mana by that payment.
/// - **Targets.** An opponent if one can be the target, then something an opponent
///   controls, then the first target offered.
/// - **Combat.** Every creature that can attack does, and attacks the first opponent. It
///   blocks with nothing.
/// - **Every other choice.** The first option: the largest X, the first way and the first
///   mode offered, its triggered abilities in the order they triggered, generic mana paid
///   from colourless first, what an effect lets it do done, and a card looked at left on
///   top of the library.
///
/// Among equals it takes the first, so it never draws a random number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Curve {
    /// For each look at an opening hand, the fewest and the most lands a kept hand holds.
    pub keep: Vec<(u32, u32)>,
}

impl Curve {
    pub const NAME: &'static str = "curve";
    pub const VERSION: &'static str = "2";
}

impl Default for Curve {
    /// Keep seven cards with two to five lands, the same after one mulligan, and one to
    /// five after two; keep anything after three.
    fn default() -> Self {
        Self {
            keep: vec![(2, 5), (2, 5), (1, 5)],
        }
    }
}

fn is_land(game: &Game, id: ObjectId) -> bool {
    game.object(id)
        .is_some_and(|object| object.printed.types.iter().any(|kind| kind == "land"))
}

fn mana_value(game: &Game, id: ObjectId) -> u32 {
    game.chars(id).map_or(0, |chars| chars.mana_value())
}

/// The first option with the highest score among those that have one.
fn best(options: &[Choice], score: impl Fn(&Choice) -> Option<u32>) -> Option<usize> {
    let scored = options
        .iter()
        .enumerate()
        .filter_map(|(place, option)| Some((score(option)?, place)));
    scored
        .max_by_key(|(score, place)| (*score, std::cmp::Reverse(*place)))
        .map(|(_, place)| place)
}

impl Chooser for Curve {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let me = decision.player;
        let options = &decision.options;
        let place = |wanted: Choice| options.iter().position(|option| *option == wanted);
        let hand = &game.players[me].hand;
        let lands = hand.iter().filter(|id| is_land(game, **id)).count() as u32;
        let chosen = match &decision.asked {
            Asked::Mulligan => {
                let look = game.players[me].mulligans as usize;
                let (fewest, most) = self.keep.get(look).copied().unwrap_or((0, u32::MAX));
                place(if (fewest..=most).contains(&lands) {
                    Choice::Keep
                } else {
                    Choice::Mulligan
                })
            }
            Asked::Bottom | Asked::Discard => best(options, |option| match option {
                Choice::Object(id) if is_land(game, *id) => {
                    Some(if lands > 4 { u32::MAX } else { 0 })
                }
                Choice::Object(id) => Some(1 + mana_value(game, *id)),
                _ => None,
            }),
            Asked::Priority => {
                let mine =
                    game.active == me && game.stack.is_empty() && (game.rules.main_phase)(game);
                let land = options
                    .iter()
                    .position(|option| matches!(option, Choice::PlayLand { .. }));
                let spell = best(options, |option| match option {
                    Choice::Cast { card, .. } => Some(mana_value(game, *card)),
                    _ => None,
                });
                land.or(spell).filter(|_| mine)
            }
            Asked::Target { .. } => best(options, |option| match option {
                Choice::Target(Target::Player(player)) => Some(if *player == me { 0 } else { 2 }),
                Choice::Target(Target::Object(id)) => {
                    let theirs = game.chars(*id).is_some_and(|chars| chars.controller != me);
                    Some(u32::from(theirs))
                }
                _ => None,
            }),
            Asked::Cost(_) => place(Choice::No),
            Asked::Attack(_) => options
                .iter()
                .position(|option| matches!(option, Choice::Target(Target::Player(_)))),
            _ => None,
        };
        chosen.unwrap_or(0)
    }
}
