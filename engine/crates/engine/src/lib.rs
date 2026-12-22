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

// First, so that every module can name a word with `word!`.
#[macro_use]
mod word;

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
mod played;
pub mod policy;
mod problem;
pub mod rng;
pub mod scenario;
#[cfg(feature = "schema")]
pub mod schema;
mod state;
mod view;

pub use choice::{Asked, Choice, Chooser, Decision, First, Random, Seats, ask};
pub use derive::{Chars, Derived};
pub use eval::{Ctx, Look};
pub use event::{Event, Move};
pub use language::Zone;
pub use play::{ACTION_LIMIT, GONE, Illegal, RESOLUTION_LIMIT};
pub use played::{
    Cards, Commanded, Commanders, DealCommanders, Hand, Legality, Played, Role, Section,
};
pub use problem::Problem;
pub use riffle_core_api::saturate;
pub use state::{
    About, Asks, Copied, Delayed, Extension, Floating, Game, Happened, Interactions, Known, Object,
    ObjectId, Permit, Player, PlayerId, Priority, Rare, Returning, Rules, Shield, Shielded, Spell,
    Target, Waiting, What, Zones,
};
pub use view::{Seen, SeenPlayer, SeenZone, View};
pub use word::{Word, Words};

/// The engine's version, which every run record names.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether a number is zero, as a field of a JSON document is left out when it is.
pub fn is_zero<T: Default + PartialEq>(number: &T) -> bool {
    *number == T::default()
}
