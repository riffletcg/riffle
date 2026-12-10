//! Playing: what a player with priority may do, casting and activating, paying costs, the
//! stack, and resolving what is on it.
//!
//! A spell is cast in the order the rules give: it goes to the stack, its modes, its
//! optional costs, the way its symbols that can be paid more than one way are paid, and its
//! X are chosen, its targets are chosen, its total cost is fixed, mana abilities may be
//! activated, and the cost is paid. If any step cannot be done the whole action is undone,
//! by putting back a copy of the state taken before it began.
//!
//! Three counts bound what the rules allow to go on for ever. A player who has acted
//! [`ACTION_LIMIT`] times in one step may only pass. When [`RESOLUTION_LIMIT`] spells and
//! abilities have resolved in a row with no player acting between them, or state-based
//! actions have been performed that many times without the game coming to rest, the game
//! is a draw, as a loop of mandatory actions is.

//!
//! The interpreter is split by what it does: the actions a player may take
//! (`actions.rs`), what they cost and paying it (`cost.rs`, with the mana sources a payment
//! plans with in `sources.rs`), casting and activating (`cast.rs`), priority and the stack
//! (`priority.rs`), the effects of what resolves (`effects.rs`, one file to each kind of
//! effect under `effects/`), and what the game marks beside characteristics
//! (`designations.rs`).

use crate::state::{ObjectId, Target};

mod actions;
mod cast;
mod cost;
mod designations;
mod effects;
mod priority;
mod sources;

/// An action that could not be completed. The state is as it was before it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Illegal;

impl std::fmt::Display for Illegal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the action is not legal now")
    }
}

impl std::error::Error for Illegal {}

/// The alternative cost of a spell cast without paying its mana cost.
pub const WITHOUT_PAYING: &str = "without paying its mana cost";

/// How often a player may act in one step before only passing is offered.
pub const ACTION_LIMIT: u32 = 300;

/// How many spells and abilities may resolve in a row, with no player acting, before the
/// game is a draw.
pub const RESOLUTION_LIMIT: u32 = 300;

/// The largest value offered for X.
const X_LIMIT: u32 = 30;

/// What stands in a target slot that was left empty or whose target is no longer legal: no
/// object has this number.
pub const GONE: Target = Target::Object(GONE_OBJECT);

/// The number no object has.
const GONE_OBJECT: ObjectId = ObjectId(0);
