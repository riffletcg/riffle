//! Riffle's search language: one parser and one evaluator.
//!
//! An expression such as `t:creature c:rg mv<=3 f:modern usd<5` is read for a game with
//! [`parse`], which knows that game's fields, and is then evaluated over rows of plain data
//! with [`Query::matches`]. The crate owns no storage: whoever calls it brings the rows. A
//! search is answered from a [`SearchIndex`], which folds the rows' text once, end to end in
//! one buffer, so that a host that keeps one asks it any number of searches. A host that
//! keeps rows of its own folds each once into a [`FoldedRow`]. A search for a name that
//! matches nothing offers the nearest name the rows have ([`suggest`]).
//!
//! The same expressions are the predicates of format definitions, so a list is checked with
//! the evaluator a search uses.
//!
//! Prose, such as a game's rules and rules questions, is searched apart, by its words, with
//! [`search_text`].

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod dataset;
mod eval;
pub mod fields;
mod index;
mod order;
mod parse;
pub mod suggest;
mod text;

use riffle_core_api::QueryError;

pub use dataset::search_dataset;
pub use eval::FoldedRow;
pub use index::SearchIndex;
pub use order::{Place, order, place};
pub use parse::{Colors, Expr, MAX_DEPTH, Operand, Operator, Query, Term, decimal, parse};
pub use text::search_text;

/// The errors in search text for a game; none when it can be read.
pub fn check(game: &str, text: &str) -> Vec<QueryError> {
    parse(game, text).err().unwrap_or_default()
}
