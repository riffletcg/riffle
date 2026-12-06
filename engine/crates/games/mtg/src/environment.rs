//! Magic played one decision at a time, over plain data: the engine's environment with
//! Magic's rules. `riffle_engine::environment` says how it works.

use riffle_engine::Problem;
pub use riffle_engine::environment::{
    Asking, Entry, Logged, Observation, Offered, Plays, Seat, State, Table, VERSION,
};

use crate::RULES;

/// Deal a game of Magic and play it until a person must decide or it ends.
pub fn reset(seed: u64, table: Table) -> Result<Observation, Problem> {
    riffle_engine::environment::reset(&RULES, seed, table)
}

/// Give the person asked the option at `action`, and play on until a person must decide
/// again or the game ends.
pub fn step(state: State, action: usize) -> Result<Observation, Problem> {
    riffle_engine::environment::step(&RULES, state, action)
}
