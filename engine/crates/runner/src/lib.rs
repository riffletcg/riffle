//! Experiments on Riffle's rules engine.
//!
//! An experiment is a definition: a list, the releases to read it with, a seed, a number
//! of games, and what to estimate. [`run`] plays the games, each from a random stream of
//! its own that the seed and the game's number give, so the same seed and definition give
//! the same results on any number of threads and in any build. Every estimate is stated
//! the platform's way, with its sample, its interval, and its method, and every estimate
//! that has a closed form is set beside the core's exact value and checked against it.
//!
//! A native build writes a run folder the platform reads: `estimates.parquet`,
//! `experiment.json`, and a run record, `ro-crate-metadata.json`, whose SHA-256 is the
//! run's id. A WebAssembly build returns the same rows as plain data and writes nothing.
//!
//! Four kinds of experiment run today. `draws` shuffles a deck and looks at opening hands
//! and the cards seen by each turn, with no game played. `goldfish` plays the deck out by
//! one stated policy against an opponent who does nothing. `draft` opens a cube's packs by
//! its recipe and deals them to a pod of seats, sealed or drafted by stated policies, and
//! plays no game with the pools. `matchup` plays two decks against each other under the
//! full rules. Draws, goldfish, and matchup runs play Magic and Flesh and Blood.
//!
//! A game a person plays one decision at a time is a run too: [`game::folder`] replays it
//! from its state and writes its record, with the log of every choice made.

#![forbid(unsafe_code)]

pub mod about;
pub mod catalog;
pub mod coverage;
pub mod definition;
mod draft;
mod draws;
pub mod exact;
#[cfg(not(target_arch = "wasm32"))]
pub mod files;
pub mod forge;
pub mod game;
mod goldfish;
mod groups;
mod list;
mod matchup;
mod plan;
mod recipe;
pub mod record;
pub mod results;
mod run;
pub mod statistics;
mod tally;

/// The runner's version, which every run record names.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use about::{About, generator};
pub use catalog::Catalog;
pub use coverage::{Coverage, coverage};
pub use definition::Experiment;
pub use goldfish::label;
pub use results::{COLUMNS, Row};
pub use run::{Behaviours, GAMES, Inputs, Played, Results, parameters, play, played, run};
