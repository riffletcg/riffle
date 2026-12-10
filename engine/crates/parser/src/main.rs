//! `riffle-parse`: read a catalog's cards for a behaviours release, and measure how much of
//! a set of cards the parser reads and how far what it reads is trusted.
//!
//! `riffle-parse release` reads a catalog's faces on standard input, one JSON object to a
//! line in the form of the catalog's `faces` table, with the values in its `extra` column
//! (power, toughness, loyalty) beside the others. It writes, for each item in the order of
//! the items' ids, one JSON object to a line: the parser's version, the item's behaviour
//! document, and the lines of its text not read. An item whose every line reads has a
//! document whose source is `parsed`; any other has one whose source is
//! `needs_engine_change`, and the lines are named.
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
mod release;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    const USAGE: &str = "usage: riffle-parse release < <faces.jsonl>
       riffle-parse measure <cards.json> <behaviours folder> [--json <report.json>]";
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let ran = match arguments.as_slice() {
        [command] if command == "release" => {
            release::run(std::io::stdin().lock(), std::io::stdout().lock())
        }
        [command, cards, folder] if command == "measure" => measure::run(cards, folder, None),
        [command, cards, folder, flag, json] if command == "measure" && flag == "--json" => {
            measure::run(cards, folder, Some(std::path::Path::new(json)))
        }
        _ => Err(USAGE.to_owned()),
    };
    match ran {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            std::process::ExitCode::from(2)
        }
    }
}

/// A WebAssembly build has no files to read; the library is its interface.
#[cfg(target_arch = "wasm32")]
fn main() {}
