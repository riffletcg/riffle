//! What the rules engine's tests share: the behaviours releases the repository keeps, one
//! check of a game's scenarios, and the random games its property tests play.

#![forbid(unsafe_code)]

pub mod properties;
pub mod scenarios;

use std::path::PathBuf;
use std::sync::OnceLock;

use riffle_engine::library::Library;

/// The games whose behaviours release the repository keeps, each read at most once in a
/// test program.
static RELEASES: [(&str, OnceLock<Library>); 2] =
    [("mtg", OnceLock::new()), ("fab", OnceLock::new())];

/// The folder of a game's behaviours release in the repository.
pub fn folder(game: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../behaviours")
        .join(game)
}

/// A game's behaviours release, read the first time it is asked for.
pub fn release(game: &str) -> &'static Library {
    let (_, kept) = RELEASES
        .iter()
        .find(|(code, _)| *code == game)
        .unwrap_or_else(|| panic!("the repository keeps no behaviours release for {game}"));
    kept.get_or_init(|| Library::read(&folder(game)).expect("the behaviours release reads"))
}
