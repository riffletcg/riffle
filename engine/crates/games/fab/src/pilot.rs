//! The goldfish pilot: a simple, fixed way of playing a deck out with no one to answer.

use riffle_engine::goldfish::{best, target_score};
use riffle_engine::policy::{Known, Params, Policy};
use riffle_engine::word;
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId};

/// Attacks as hard as it can.
///
/// - **Its turn.** With priority on its own turn, it plays a card or activates an ability
///   when one is offered: first one with go again, then the attack with the most power,
///   then anything else, and passes when none is offered. A card's power counts for an
///   attack card, and a weapon's for its attack.
/// - **Paying.** It pitches the card with the most pitch, so the fewest cards are given
///   up.
/// - **The arsenal.** It keeps the card with the most power from its hand there.
/// - **Targets.** An opponent if one can be the target, then something an opponent
///   controls, then the first target offered.
/// - **Every other choice.** The first option: it defends with nothing, plays no reaction
///   on another's turn, and puts its pitched cards on the bottom in the order they were
///   pitched.
///
/// Among equals it takes the first, so it never draws a random number, and it keeps
/// nothing from one decision to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strike;

impl Strike {
    pub const NAME: &'static str = "strike";
    pub const VERSION: &'static str = "1";
    /// It takes no parameters.
    pub const KNOWN: Known = Known {
        name: Self::NAME,
        version: Self::VERSION,
        about: "Flesh and Blood's pilot, which attacks as hard as it can and takes no mulligan.",
        params: &[],
        defaults: Params::new,
        build: |params, _| params.is_empty().then(|| Box::new(Self) as Box<dyn Policy>),
    };
}

fn power(game: &Game, id: ObjectId) -> u32 {
    let power = game.chars(id).and_then(|chars| chars.power).unwrap_or(0);
    u32::try_from(power).unwrap_or(0)
}

/// How much the pilot wants to play or activate what an option names: go again first, then
/// an attack, then power.
fn wanted(game: &Game, option: &Choice) -> Option<(bool, bool, u32)> {
    let (object, attacks) = match option {
        Choice::Cast { card, .. } => {
            let attack = game
                .chars(*card)
                .is_some_and(|chars| chars.is_a(word!("attack")));
            (*card, attack)
        }
        Choice::Activate { source, .. } => (*source, true),
        _ => return None,
    };
    let go_again = game
        .chars(object)
        .is_some_and(|chars| chars.has_keyword(word!("go again")));
    let power = if attacks { power(game, object) } else { 0 };
    Some((go_again, attacks, power))
}

impl Chooser for Strike {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let me = decision.player;
        let options = &decision.options;
        let pitch = |id: &ObjectId| game.object(*id).and_then(|object| object.printed.pitch);
        let chosen = match &decision.asked {
            Asked::Priority if game.active == me => best(options, |option| wanted(game, option)),
            Asked::Pitch => best(options, |option| match option {
                Choice::Object(id) => pitch(id),
                _ => None,
            }),
            Asked::Arsenal => best(options, |option| match option {
                Choice::Object(id) => Some(power(game, *id)),
                _ => None,
            }),
            Asked::Target { .. } => best(options, |option| target_score(game, me, option)),
            _ => None,
        };
        chosen.unwrap_or(0)
    }
}

impl Policy for Strike {
    fn named(&self) -> (&'static str, &'static str) {
        (Self::NAME, Self::VERSION)
    }

    fn told(&mut self, _: &Game, _: &Decision, _: usize) {}
}
