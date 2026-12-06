//! The plain data that crosses from the core into every host language.
//!
//! Every type here is a record or an enumeration of strings, numbers, lists, and maps. Nothing
//! with a lifetime, a generic parameter, a trait object, a pointer, or a callback is defined
//! here, so the same value means the same thing in Rust, Python, TypeScript, Swift, and Kotlin.
//! Each type is annotated for the three binding generators behind the `python`, `uniffi`, and
//! `wasm` features; with none of them enabled the crate is serde types and nothing else.

#![cfg_attr(
    not(any(feature = "python", feature = "uniffi", feature = "wasm")),
    forbid(unsafe_code)
)]

mod codes;
mod json;

use std::collections::HashMap;

pub use codes::Code;
pub use imports::*;
pub use json::{bytes_to_text, from_json, text_to_bytes, to_json};
pub use keys::*;
pub use recognition::*;
pub use sync::*;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// The version of the core, which every result names.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Defines a record that crosses: public fields, the serde traits, and each generator's marks.
macro_rules! record {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$field_meta:meta])* pub $field:ident : $ty:ty, )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
        #[cfg_attr(feature = "wasm", derive(tsify::Tsify), tsify(hashmap_as_object))]
        #[cfg_attr(
            feature = "python",
            pyo3::pyclass(get_all, frozen, eq, from_py_object, module = "riffle_core")
        )]
        pub struct $name {
            $( $(#[$field_meta])* pub $field: $ty, )*
        }

        #[cfg(feature = "python")]
        #[pyo3::pymethods]
        impl $name {
            #[new]
            #[allow(clippy::too_many_arguments)]
            fn py_new($( $field: $ty ),*) -> Self {
                Self { $( $field ),* }
            }

            fn __repr__(&self) -> String {
                format!("{self:?}")
            }
        }
    };
}

/// Defines an enumeration of plain names that crosses.
macro_rules! choice {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $( $(#[$variant_meta:meta])* $variant:ident, )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "snake_case")]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        #[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
        #[cfg_attr(
            feature = "python",
            pyo3::pyclass(frozen, eq, eq_int, from_py_object, module = "riffle_core")
        )]
        pub enum $name {
            $( $(#[$variant_meta])* $variant, )*
        }
    };
}

// These modules come after the two macros because they define their types with them.
mod imports;
mod keys;
mod recognition;
mod sync;

/// One value of a row or of a problem's parameters.
///
/// In JSON a value is written bare: a boolean, a string, a number, a list of strings, or an
/// object of strings. A boolean comes first, because Python's booleans are also integers.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify), tsify(hashmap_as_object))]
#[cfg_attr(feature = "python", derive(pyo3::FromPyObject, pyo3::IntoPyObject))]
pub enum Value {
    /// Yes or no, such as whether an item is collectible.
    Boolean(bool),
    /// A whole number, such as a count.
    Integer(i64),
    /// A number that may have a fraction, such as a cost of one half.
    Number(f64),
    /// Text, such as a name or a decimal price.
    Text(String),
    /// Several texts, such as an item's tags.
    Texts(Vec<String>),
    /// Texts by key, such as legality by format or price by currency.
    Map(#[serde(serialize_with = "json::sorted")] HashMap<String, String>),
}

record! {
    /// What judged a result: the core's version and the release whose data it read.
    pub struct Stamp {
        pub core_version: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub release: Option<String>,
    }
}

impl Stamp {
    /// Stamp a result of this core that read the given release, if it read one.
    pub fn new(release: Option<String>) -> Self {
        Self {
            core_version: VERSION.to_owned(),
            release,
        }
    }
}

choice! {
    /// How much a problem matters.
    pub enum Severity {
        /// The list or document is wrong.
        Error,
        /// Something a person should look at that does not make the list wrong.
        Warning,
    }
}

record! {
    /// A stretch of text, counted in Unicode scalar values from the start of the text.
    pub struct Span {
        pub start: u32,
        pub end: u32,
    }
}

record! {
    /// Something wrong with a list or a document, as a code and its parameters, never prose.
    ///
    /// `path` is a JSON Pointer into the list or document the problem is about, such as
    /// `/entries/3` or `/limits/0/where`; a line of list text that became no entry is
    /// `/lines/<number>`.
    pub struct Problem {
        pub code: String,
        pub severity: Severity,
        pub path: String,
        #[serde(default, skip_serializing_if = "HashMap::is_empty", serialize_with = "json::sorted")]
        pub params: HashMap<String, Value>,
    }
}

record! {
    /// Something wrong with a search expression: a code, its parameters, and where it is.
    pub struct QueryError {
        pub code: String,
        #[serde(default, skip_serializing_if = "HashMap::is_empty", serialize_with = "json::sorted")]
        pub params: HashMap<String, Value>,
        pub span: Span,
    }
}

record! {
    /// An option chosen for an entry, such as a unit's upgrade.
    pub struct Choice {
        pub count: u32,
        pub name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub points: Option<u32>,
    }
}

record! {
    /// One line of a list: a count of an item in a section, as written.
    ///
    /// `section` is a path of lower-case names joined by `/`, such as `main` or `main/lands`.
    /// `qualifier` holds the words that tell two items of one name apart, such as a pitch
    /// colour. `external_id` is an identifier in the form `<scheme>:<value>` that a host
    /// already holds for the line; list text never carries one.
    pub struct Entry {
        pub line: u32,
        pub input: String,
        pub count: u32,
        pub name: String,
        pub section: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub qualifier: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub set_code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub collector_number: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub finish: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub points: Option<u32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub options: Vec<Choice>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub external_id: Option<String>,
    }
}

record! {
    /// List text read into entries, with a problem for every line that could not be read.
    pub struct ListText {
        pub stamp: Stamp,
        pub game: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub title: Option<String>,
        pub entries: Vec<Entry>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A name an item goes by, in any language, as a release holds it.
    pub struct NameRow {
        pub item_id: String,
        pub name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub qualifier: Option<String>,
    }
}

record! {
    /// A product a list line can be pinned to: a printing by its set and number.
    pub struct ProductRow {
        pub product_id: String,
        pub item_id: String,
        pub set_code: String,
        pub collector_number: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub external_ids: Vec<String>,
    }
}

choice! {
    /// What a line was matched by.
    pub enum How {
        ExternalId,
        SetAndNumber,
        Name,
    }
}

record! {
    /// An item a line might have meant when more than one fits.
    pub struct Alternative {
        pub item_id: String,
        pub name: String,
    }
}

record! {
    /// An entry with the item and product it resolved to, and how.
    pub struct ResolvedEntry {
        pub entry: Entry,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub item_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub product_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub how: Option<How>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub alternatives: Vec<Alternative>,
    }
}

record! {
    /// A list whose lines have been matched against a release's names and products.
    pub struct ResolvedList {
        pub stamp: Stamp,
        pub game: String,
        pub entries: Vec<ResolvedEntry>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One row of plain data a search expression is evaluated over.
    pub struct Row {
        pub id: String,
        #[serde(serialize_with = "json::sorted")]
        pub fields: HashMap<String, Value>,
    }
}

choice! {
    /// What a format check concluded.
    pub enum Verdict {
        Legal,
        NotLegal,
        /// The core could not judge; the list must be shown as not checked, never as legal.
        NotChecked,
    }
}

record! {
    /// A list checked against a format definition.
    pub struct Check {
        pub stamp: Stamp,
        pub game: String,
        pub format: String,
        pub market: String,
        pub verdict: Verdict,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// The rows a search expression matched, or why it could not be read.
    pub struct Matches {
        pub stamp: Stamp,
        pub ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub errors: Vec<QueryError>,
    }
}

record! {
    /// An exact probability as a fraction in lowest terms, with its nearest double.
    pub struct Exact {
        pub numerator: String,
        pub denominator: String,
        pub value: f64,
    }
}

record! {
    /// The chance of drawing a number of wanted cards: exactly, at least, and at most.
    pub struct Odds {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub exactly: Option<Exact>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at_least: Option<Exact>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at_most: Option<Exact>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One exact probability.
    pub struct Chance {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub chance: Option<Exact>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A distribution: the chance of each count from zero upward.
    pub struct Distribution {
        pub stamp: Stamp,
        pub chances: Vec<Exact>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A group of cards in a deck and how many of them a draw must hold.
    pub struct CardGroup {
        pub size: u32,
        pub at_least: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at_most: Option<u32>,
    }
}

record! {
    /// One look at an opening hand: how many cards are drawn, and the counts of wanted cards
    /// that are kept.
    pub struct Look {
        pub cards: u32,
        pub keep_at_least: u32,
        pub keep_at_most: u32,
    }
}

record! {
    /// One look of a mulligan table: the chance of reaching it, of keeping at it, and of
    /// having kept by the end of it.
    pub struct Kept {
        pub reached: Exact,
        pub kept: Exact,
        pub kept_by_now: Exact,
    }
}

record! {
    /// The chance of keeping at each look of a mulligan rule.
    pub struct Mulligans {
        pub stamp: Stamp,
        pub looks: Vec<Kept>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Identical resource sources in a deck, and the kinds of resource each can make.
    pub struct Source {
        pub makes: Vec<String>,
        pub count: u32,
    }
}

record! {
    /// A cost: resources of named kinds, and a number payable with any kind.
    pub struct Cost {
        #[serde(serialize_with = "json::sorted")]
        pub kinds: HashMap<String, u32>,
        pub generic: u32,
    }
}

record! {
    /// Whether a cost can be paid from the sources among the cards seen.
    ///
    /// `castable` is the chance the sources seen can pay the cost. `enough_sources` is the
    /// chance of seeing as many sources as the cost's total, of any kind. `given_enough` is
    /// the first divided by the second: the chance the kinds are right when the count is.
    pub struct Castability {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub castable: Option<Exact>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub enough_sources: Option<Exact>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub given_enough: Option<Exact>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One row of a table, by its columns' names. A column with no value is left out.
    pub struct TableRow {
        #[serde(serialize_with = "json::sorted")]
        pub columns: HashMap<String, Value>,
    }
}

record! {
    /// A game's search dataset as the core searches it and matches lists against it: a row
    /// for each printing, the names each item goes by, and the printings a set and number
    /// are matched by. A printing's item is its product's `item_id`, and an item's own name
    /// is the first of its names.
    ///
    /// `collectible` names the items a list can be built from, such as a card and not a
    /// token, an emblem, or an art card. A list's lines are matched only to them: a host
    /// gives the resolver only the names and printings of these items.
    pub struct SearchDataset {
        pub stamp: Stamp,
        pub rows: Vec<Row>,
        pub names: Vec<NameRow>,
        pub products: Vec<ProductRow>,
        pub collectible: Vec<String>,
    }
}

record! {
    /// A share of successes in a sample, with its interval and the method that gave it.
    ///
    /// `value` is `successes` divided by `n`. A sample of nothing has no value and no
    /// interval, since it estimates nothing; it is never a share of zero.
    pub struct Proportion {
        pub stamp: Stamp,
        pub successes: u64,
        pub n: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub value: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub interval_low: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub interval_high: Option<f64>,
        pub level: f64,
        pub method: String,
        pub method_version: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One zone of a list, such as its main deck: each card's name and its copies.
    pub struct Zone {
        #[serde(serialize_with = "json::sorted")]
        pub cards: HashMap<String, u32>,
    }
}

record! {
    /// The swaps between every two of a set of lists, by their places in the set: a swap is
    /// one card out and one in.
    pub struct Swaps {
        pub stamp: Stamp,
        pub swaps: Vec<Vec<u32>>,
    }
}

record! {
    /// Copies of one card of a main deck, as a list's shape reads them: its type line, its
    /// mana value, and whether it is a basic land. A card the release lacks has no type line.
    pub struct ShapeCard {
        pub count: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub type_line: Option<String>,
        pub mana_value: f64,
        pub basic: bool,
    }
}

record! {
    /// The share of a main deck's cards of one card type.
    pub struct TypeShare {
        pub card_type: String,
        pub share: f64,
    }
}

record! {
    /// How a list plays: the share of its spells at each mana value, the last share holding
    /// every higher one too, and the share of its cards of each card type.
    pub struct Shape {
        pub stamp: Stamp,
        pub curve: Vec<f64>,
        pub types: Vec<TypeShare>,
    }
}

record! {
    /// A table of a round already played: two players, or one with a bye, and the games each
    /// won once the result is recorded. A player who is no longer known is none.
    pub struct PlayedTable {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub first: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub second: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub first_wins: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub second_wins: Option<u32>,
    }
}

record! {
    /// A player's place: points, and the matches won, lost, and drawn.
    pub struct Standing {
        pub player: String,
        pub points: u32,
        pub wins: u32,
        pub losses: u32,
        pub draws: u32,
    }
}

record! {
    /// The players' places, best first.
    pub struct Standings {
        pub stamp: Stamp,
        pub standings: Vec<Standing>,
    }
}

record! {
    /// A table of a round to play: two players, or one with a bye.
    pub struct Pairing {
        pub first: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub second: Option<String>,
    }
}

record! {
    /// The tables of the next round, in order.
    pub struct Round {
        pub stamp: Stamp,
        pub tables: Vec<Pairing>,
    }
}

impl Problem {
    /// Build a problem from its code, the path it is about, and its parameters.
    pub fn new(code: Code, path: impl Into<String>, params: &[(&str, Value)]) -> Self {
        Self {
            code: code.as_str().to_owned(),
            severity: code.severity(),
            path: path.into(),
            params: named(params),
        }
    }
}

impl QueryError {
    /// Build a query error from its code, where it is, and its parameters.
    pub fn new(code: Code, span: Span, params: &[(&str, Value)]) -> Self {
        Self {
            code: code.as_str().to_owned(),
            params: named(params),
            span,
        }
    }
}

fn named(params: &[(&str, Value)]) -> HashMap<String, Value> {
    params
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<u32> for Value {
    fn from(number: u32) -> Self {
        Self::Integer(i64::from(number))
    }
}

impl From<usize> for Value {
    fn from(number: usize) -> Self {
        Self::Integer(i64::try_from(number).unwrap_or(i64::MAX))
    }
}

impl From<i64> for Value {
    fn from(number: i64) -> Self {
        Self::Integer(number)
    }
}

impl From<u64> for Value {
    fn from(number: u64) -> Self {
        Self::Integer(i64::try_from(number).unwrap_or(i64::MAX))
    }
}
