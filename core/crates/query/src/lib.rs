//! Riffle's search language: one parser and one evaluator.
//!
//! An expression such as `t:creature c:rg mv<=3 f:modern usd<5` is read for a game with
//! [`parse`], which knows that game's fields, and is then evaluated over rows of plain data
//! with [`Query::matches`]. The crate owns no storage: whoever calls it brings the rows.
//!
//! The same expressions are the predicates of format definitions, so a list is checked with
//! the evaluator a search uses.

#![forbid(unsafe_code)]

mod dataset;
mod eval;
pub mod fields;
mod parse;

use riffle_core_api::{Matches, QueryError, Row, Stamp};

pub use dataset::search_dataset;
pub use parse::{Colors, Expr, MAX_DEPTH, Operand, Operator, Query, Term, decimal, parse};

/// The errors in search text for a game; none when it can be read.
pub fn check(game: &str, text: &str) -> Vec<QueryError> {
    parse(game, text).err().unwrap_or_default()
}

/// The rows a search matches, in the order given, or the errors in the search text.
pub fn matching(game: &str, text: &str, rows: &[Row], release: Option<String>) -> Matches {
    let (ids, errors) = match parse(game, text) {
        Ok(query) => {
            let matched = rows.iter().filter(|row| query.matches(row));
            (matched.map(|row| row.id.clone()).collect(), Vec::new())
        }
        Err(errors) => (Vec::new(), errors),
    };
    Matches {
        stamp: Stamp::new(release),
        ids,
        errors,
    }
}
