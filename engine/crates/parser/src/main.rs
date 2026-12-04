//! `riffle-parse`: measure how much of a set of cards the parser reads, and how far what it
//! reads is trusted.
//!
//! `riffle-parse measure <cards> <behaviours folder>` reads cards in Scryfall's card form,
//! as a JSON array or one card to a line, and prints, for each set by its release date, the
//! cards in it and how many reach each status:
//!
//! - **written**: the parser read every line of the card's text;
//! - **executes**: the interpreter accepts the behaviour, and four two-player games with
//!   twelve copies of the card in each deck and every choice made at random end within
//!   their bounds, with no panic, and with every card in one zone;
//! - **tested**: the card has a hand-written behaviour whose scenarios all pass with the
//!   parsed behaviour put in its place.
//!
//! It also prints how many of the cards with a hand-written behaviour the parser cannot
//! read, which is the fallback, and the change across Bloomburrow's rewording: each card
//! whose text says a permanent "enters" is read again as it was worded before, when it
//! "enters the battlefield", and the two behaviours are compared. With `--json <file>` it
//! also writes the counts and every line it could not read.

#[cfg(not(target_arch = "wasm32"))]
mod measure;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    measure::main()
}

/// A WebAssembly build has no files to read; the library is its interface.
#[cfg(target_arch = "wasm32")]
fn main() {}
