//! Riffle's rules engine: the state of a game, the behaviour language that says what each
//! item does, and the interpreter that plays it out.
//!
//! The engine knows what card games share: zones, objects, a stack, priority, costs,
//! targets, events and what replaces or watches them, and continuous effects in layers. A
//! game's own rules (its turn, its state-based actions, its mulligan) come from that
//! game's module, which hands the engine a [`Rules`]. Every choice a player makes is put
//! to a [`Chooser`], and every random number comes from a [`rng::Stream`], so the same
//! choices from the same seed give the same game in every build.

#![forbid(unsafe_code)]

mod choice;
mod derive;
pub mod draft;
pub mod environment;
mod eval;
mod event;
pub mod goldfish;
pub mod language;
pub mod library;
pub mod mana;
mod play;
pub mod policy;
mod problem;
pub mod rng;
mod state;
mod view;

pub use choice::{Asked, Choice, Chooser, Decision, First, Random, Seats, ask};
pub use derive::{Chars, Derived};
pub use eval::{Ctx, Look};
pub use event::{Event, Move};
pub use language::Zone;
pub use play::{ACTION_LIMIT, GONE, Illegal, RESOLUTION_LIMIT};
pub use problem::Problem;
pub use state::{
    About, Asks, Delayed, Floating, Game, Happened, Known, Object, ObjectId, Permit, Player,
    PlayerId, Returning, Rules, Shield, Shielded, Spell, Target, Waiting, What, ZONES,
};
pub use view::{Seen, SeenPlayer, View};

/// The engine's version, which every run record names.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
