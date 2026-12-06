//! The goldfish pilot: a simple, fixed way of playing a deck out with no one to answer.

use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, Target};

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
/// Among equals it takes the first, so it never draws a random number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strike;

impl Strike {
    pub const NAME: &'static str = "strike";
    pub const VERSION: &'static str = "1";
}

fn power(game: &Game, id: ObjectId) -> u32 {
    let power = game.chars(id).and_then(|chars| chars.power).unwrap_or(0);
    u32::try_from(power).unwrap_or(0)
}

/// How much the pilot wants to play or activate what an option names.
fn wanted(game: &Game, option: &Choice) -> Option<u32> {
    let (object, attacks) = match option {
        Choice::Cast { card, .. } => {
            let attack = game
                .chars(*card)
                .is_some_and(|chars| chars.subtypes.contains("attack"));
            (*card, attack)
        }
        Choice::Activate { source, .. } => (*source, true),
        _ => return None,
    };
    let go_again = game
        .chars(object)
        .is_some_and(|chars| chars.has_keyword("go again"));
    let power = if attacks { power(game, object) } else { 0 };
    Some(u32::from(go_again) * 1_000 + u32::from(attacks) * 100 + power)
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
            Asked::Target { .. } => best(options, |option| match option {
                Choice::Target(Target::Player(player)) => Some(if *player == me { 0 } else { 2 }),
                Choice::Target(Target::Object(id)) => {
                    let theirs = game.chars(*id).is_some_and(|chars| chars.controller != me);
                    Some(u32::from(theirs))
                }
                _ => None,
            }),
            _ => None,
        };
        chosen.unwrap_or(0)
    }
}
