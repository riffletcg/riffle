//! Lists: text read into entries, entries resolved against a release, a resolved list
//! checked against a format written as data, and how far apart two lists are and how a
//! list plays.
//!
//! The crate owns no storage. [`parse`] needs only the text; [`resolve`] and [`check`] take
//! the rows of a release from whoever calls them, and a [`Resolver`] keeps a release's rows
//! ready to match many lists against.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod check;
pub mod format;
pub mod measures;
mod resolve;
mod rules;
mod text;

pub use check::check;
pub use measures::{distance, shape, swaps};
pub use resolve::{Resolver, resolve};
pub use text::parse;

#[cfg(test)]
mod tests {
    use riffle_core_query::fields::GAMES;

    #[test]
    fn every_game_the_core_knows_has_a_way_to_read_its_lists() {
        for game in GAMES {
            assert!(
                super::text::dialect(game).is_some(),
                "{game} has search fields and no list dialect"
            );
        }
        assert!(super::text::dialect("chess").is_none());
    }
}
