//! The goldfish pilot: a simple, fixed way of playing a deck out with no one to answer.

use riffle_engine::goldfish::{best, target_score};
use riffle_engine::policy::{Known, Params, Policy, read};
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, Target, saturate};
use serde::Deserialize;
use serde_json::json;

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
/// Among equals it takes the first, so it never draws a random number, and it keeps
/// nothing from one decision to the next.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    /// For each look at an opening hand, the fewest and the most lands a kept hand holds.
    /// A look past the end of the table keeps any hand, so with no table every hand is kept.
    #[serde(default)]
    pub keep: Vec<(u32, u32)>,
}

impl Curve {
    pub const NAME: &'static str = "curve";
    pub const VERSION: &'static str = "2";
    /// It takes its table of opening hands, `keep`; given none, it keeps by its default
    /// table, and given an empty one, it keeps every hand.
    pub const KNOWN: Known = Known {
        name: Self::NAME,
        version: Self::VERSION,
        about: "Magic's pilot, which plays its lands and the spells it can cast, the most \
                expensive first, and keeps opening hands by its table: for each look, the fewest \
                and the most lands a kept hand holds. Left out, the table is its default, as the \
                engine's version() lists it; empty, every hand is kept.",
        params: &["keep"],
        defaults: || {
            let keep = Self::default().keep;
            Params::from_iter([("keep".to_owned(), json!(keep))])
        },
        build: |params, _| Some(Box::new(read::<Self>(params)?)),
    };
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

impl Chooser for Curve {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let me = decision.player;
        let options = &decision.options;
        let place = |wanted: Choice| options.iter().position(|option| *option == wanted);
        let hand = &game.player(me).hand;
        let lands = saturate(hand.iter().filter(|id| is_land(game, **id)).count());
        let chosen = match &decision.asked {
            Asked::Mulligan => {
                let look = game.player(me).mulligans as usize;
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
                    game.active == me && game.stack().is_empty() && (game.rules.main_phase)(game);
                let land = options
                    .iter()
                    .position(|option| matches!(option, Choice::PlayLand { .. }));
                let spell = best(options, |option| match option {
                    Choice::Cast { card, .. } => Some(mana_value(game, *card)),
                    _ => None,
                });
                land.or(spell).filter(|_| mine)
            }
            Asked::Target { .. } => best(options, |option| target_score(game, me, option)),
            Asked::Cost(_) => place(Choice::No),
            Asked::Attack(_) => options
                .iter()
                .position(|option| matches!(option, Choice::Target(Target::Player(_)))),
            _ => None,
        };
        chosen.unwrap_or(0)
    }
}

impl Policy for Curve {
    fn named(&self) -> (&'static str, &'static str) {
        (Self::NAME, Self::VERSION)
    }

    fn told(&mut self, _: &Game, _: &Decision, _: usize) {}
}
