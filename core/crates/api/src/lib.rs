//! The plain data that crosses from the core into every host language.
//!
//! Every type here is a record or an enumeration of strings, numbers, lists, and maps. No type
//! here has a lifetime, a generic parameter, a trait object, a pointer, or a callback, so the
//! same value means the same thing in Rust, Python, TypeScript, Swift, and Kotlin. Each type
//! is annotated for the three binding generators behind the `python`, `uniffi`, and `wasm`
//! features; with none of them enabled the crate is serde types, the list of codes, the words
//! for each code, which every host shows through [`message`], and [`saturate`], which moves a
//! whole number between integer types.

#![cfg_attr(
    not(any(feature = "python", feature = "uniffi", feature = "wasm")),
    forbid(unsafe_code)
)]
#![warn(missing_docs)]

mod codes;
mod json;
mod number;
mod words;

use std::collections::HashMap;

pub use codes::Code;
pub use cut::*;
pub use imports::*;
pub use json::{bytes_to_text, from_json, text_to_bytes, to_json};
pub use keys::*;
pub use ledger::*;
pub use number::{Bounded, saturate};
pub use recognition::*;
pub use scan::*;
pub use sync::*;
pub use words::message;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// The version of the core, which every result names.
pub const VERSION: &str = match option_env!("RIFFLE_CORE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Defines a record that crosses: public fields, the serde traits, and each generator's marks.
///
/// A field written `pub name: Type = default,` may be left out of Python's constructor, which
/// then gives it the default; Swift and Kotlin take a field's default from its `uniffi` mark.
macro_rules! record {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$field_meta:meta])* pub $field:ident : $ty:ty $(= $default:expr)?, )*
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
            #[pyo3(signature = ($( $field $(= $default)? ),*))]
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
mod cut;
mod imports;
mod keys;
mod ledger;
mod recognition;
mod scan;
mod sync;

/// One value of a row or of a problem's parameters.
///
/// In JSON a value is written bare: a boolean, a string, a number, a list of strings, or an
/// object of strings. A boolean comes first, because Python's booleans are also integers.
/// A value is read by what it is, never by trying each kind in turn (see `json.rs`).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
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
        /// The version of the core that made the result.
        pub core_version: String,
        /// The release whose data the result read; absent when it read none.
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

/// A result of this core that read no release.
impl Default for Stamp {
    fn default() -> Self {
        Self::new(None)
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
        /// The first scalar value of the stretch, counted from zero.
        pub start: u32,
        /// The scalar value just past the stretch, counted from zero; it is not included.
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
        /// The problem's code, such as `list.name_unknown`, whose words are in the message files.
        pub code: String,
        /// How much the problem matters.
        pub severity: Severity,
        /// A JSON Pointer to what the problem is about; empty when it is about the whole.
        pub path: String,
        /// The code's parameters by name; empty when it has none.
        #[serde(default, skip_serializing_if = "HashMap::is_empty", serialize_with = "json::sorted")]
        pub params: HashMap<String, Value>,
    }
}

record! {
    /// Something wrong with a search expression: a code, its parameters, and where it is.
    pub struct QueryError {
        /// The error's code, whose words are in the message files.
        pub code: String,
        /// The code's parameters by name; empty when it has none.
        #[serde(default, skip_serializing_if = "HashMap::is_empty", serialize_with = "json::sorted")]
        pub params: HashMap<String, Value>,
        /// Where in the expression the error is.
        pub span: Span,
    }
}

record! {
    /// An option chosen for an entry, such as a unit's upgrade.
    pub struct Choice {
        /// How many of the option were chosen.
        pub count: u32,
        /// The option's name, as written.
        pub name: String,
        /// The option's points; absent when the line gives none.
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
        /// The line's number in the text, counted from one.
        pub line: u32,
        /// The line as it was written.
        pub input: String,
        /// How many copies the line holds.
        pub count: u32,
        /// The item's name, as written.
        pub name: String,
        /// The section the line is in, such as `main` or `main/lands`.
        pub section: String,
        /// The words that tell two items of one name apart; absent when the line has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub qualifier: Option<String>,
        /// The set's code, in capitals; absent when the line names no set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub set_code: Option<String>,
        /// The collector number, as written; absent when the line gives none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub collector_number: Option<String>,
        /// The finish the line marks, `foil` or `etched`; absent when it marks none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub finish: Option<String>,
        /// A unit's points, as the line gives them; absent when it gives none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub points: Option<u32>,
        /// The options chosen for a unit; empty when it has none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub options: Vec<Choice>,
        /// The line's tags and categories that name no section; empty when it has none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub tags: Vec<String>,
        /// A host's identifier for the line, as `<scheme>:<value>`; absent when it holds none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub external_id: Option<String>,
        /// The printing's edition, such as `alpha` or `unlimited`, for a game that prints one;
        /// absent when the line names none. A line that names its edition names its printing
        /// whole, so its art variation is matched too, absent meaning the normal art.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub edition: Option<String> = None,
        /// The printing's art or frame variant, such as `extended_art`; absent for the normal
        /// art or when the line names none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub art_variation: Option<String> = None,
    }
}

record! {
    /// List text read into entries, with a problem for every line that could not be read.
    pub struct ListText {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The game the text was read for, such as `mtg` or `fab`.
        pub game: String,
        /// The list's title; absent when the text gives none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub title: Option<String>,
        /// The entries, in the order of the text.
        pub entries: Vec<Entry>,
        /// What went wrong, as codes and parameters, one for every line that could not be read;
        /// empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A name an item goes by, in any language, as a release holds it.
    pub struct NameRow {
        /// The item's id.
        pub item_id: String,
        /// A name the item goes by, in any language.
        pub name: String,
        /// The words that tell the item apart from others of its name; absent when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub qualifier: Option<String>,
    }
}

record! {
    /// A product a list line can be pinned to: a printing by its set and number, and for a
    /// game that prints several of one number, such as Flesh and Blood, by its edition and art
    /// variation too.
    pub struct ProductRow {
        /// The product's id.
        pub product_id: String,
        /// The id of the item the product is a printing of.
        pub item_id: String,
        /// The set's code, in capitals.
        pub set_code: String,
        /// The collector number.
        pub collector_number: String,
        /// A host's identifiers for the product, each `<scheme>:<value>`; empty when it has none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub external_ids: Vec<String>,
        /// The publisher's id for the card, as printed; absent for a game that prints none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub card_id: Option<String> = None,
        /// The edition, such as `alpha`, `first`, `unlimited`, or `none` for a set printed in
        /// one edition; absent for a game that prints none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub edition: Option<String> = None,
        /// The art or frame variant, such as `extended_art`, several joined by `+`; absent for
        /// the normal art.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub art_variation: Option<String> = None,
        /// The frame's design, as Scryfall names it, such as `1993` or `2015`; absent for a
        /// game that prints none or a release that does not carry it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub frame: Option<String> = None,
        /// The border's colour, as Scryfall names it, such as `black` or `borderless`; absent
        /// for a game that prints none or a release that does not carry it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub border: Option<String> = None,
        /// Whether the product is a promo, as Scryfall says; absent for a game that marks none
        /// or a release that does not carry it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub promo: Option<bool> = None,
        /// 1, 2, or 3 for a card printed in a pitch triplet; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub pitch: Option<u32> = None,
    }
}

choice! {
    /// What a line was matched by.
    pub enum How {
        /// By an identifier a host already holds for the line.
        ExternalId,
        /// By its set and collector number.
        SetAndNumber,
        /// By its name.
        Name,
        /// By the person, from the cards or printings it fits.
        Chosen,
    }
}

record! {
    /// An item, or a printing of one, a line might have meant when more than one fits.
    pub struct Alternative {
        /// The item's id.
        pub item_id: String,
        /// The item's name that fits the line.
        pub name: String,
        /// The printing's product id, when the line names a set and number that several
        /// printings share; absent when the alternatives are items.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub product_id: Option<String> = None,
    }
}

record! {
    /// An entry with the item and product it resolved to, and how.
    pub struct ResolvedEntry {
        /// The entry, as it was read.
        pub entry: Entry,
        /// The item the entry was matched to; absent when it was not matched.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub item_id: Option<String>,
        /// The product the line was pinned to; absent when it was matched by name or not at all,
        /// or when several printings fit it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub product_id: Option<String>,
        /// What the line was matched by; absent when it was not matched.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub how: Option<How>,
        /// The items the name fits, or the printings the set and number fit, when more than
        /// one does; empty otherwise.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub alternatives: Vec<Alternative>,
    }
}

record! {
    /// A list whose lines have been matched against a release's names and products.
    pub struct ResolvedList {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The game the list is for.
        pub game: String,
        /// The entries, in the order of the list.
        pub entries: Vec<ResolvedEntry>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One row of plain data a search expression is evaluated over.
    pub struct Row {
        /// The row's id, which a match gives back.
        pub id: String,
        /// The row's values by field name.
        #[serde(serialize_with = "json::sorted")]
        pub fields: HashMap<String, Value>,
    }
}

choice! {
    /// What a format check concluded.
    pub enum Verdict {
        /// The list is legal in the format.
        Legal,
        /// The list breaks at least one of the format's rules.
        NotLegal,
        /// The core could not judge; the list must be shown as not checked, never as legal.
        NotChecked,
    }
}

record! {
    /// A list checked against a format definition.
    pub struct Check {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The game the list is for.
        pub game: String,
        /// The format's code; empty when its definition could not be read.
        pub format: String,
        /// Where the list is played, such as `paper` or `arena`.
        pub market: String,
        /// What the check concluded.
        pub verdict: Verdict,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// The rows a search expression matched, or why it could not be read.
    pub struct Matches {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The ids of the rows matched, in the order the rows were given.
        pub ids: Vec<String>,
        /// The name the search asks for, folded as names are compared, by which the items
        /// matched are put in order: those of that name first, then those whose name starts
        /// with it, then the rest. Absent when the search asks for no name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub asked: Option<String>,
        /// When the search asks for a name and matches nothing, the nearest name a row has, as
        /// the release writes it, to offer as "Did you mean"; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub suggestion: Option<String>,
        /// What is wrong with the expression, as codes and where; empty when it can be read.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub errors: Vec<QueryError>,
    }
}

record! {
    /// An item in a search's answer: its id, and its own name as the release gives it.
    pub struct NamedItem {
        /// The item's id.
        pub id: String,
        /// The item's own name.
        pub name: String,
    }
}

record! {
    /// The ids of a search's items in the order its answer shows them.
    pub struct Ordered {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The items' ids, first shown first.
        pub ids: Vec<String>,
    }
}

record! {
    /// An exact probability as a fraction in lowest terms, with its nearest double.
    pub struct Exact {
        /// The numerator, in decimal digits.
        pub numerator: String,
        /// The denominator, in decimal digits.
        pub denominator: String,
        /// The double nearest the fraction.
        pub value: f64,
    }
}

record! {
    /// The chance of drawing a number of wanted cards: exactly, at least, and at most.
    pub struct Odds {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The chance of drawing exactly the number wanted; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub exactly: Option<Exact>,
        /// The chance of drawing at least the number wanted; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at_least: Option<Exact>,
        /// The chance of drawing at most the number wanted; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at_most: Option<Exact>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One exact probability.
    pub struct Chance {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The chance; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub chance: Option<Exact>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A distribution: the chance of each count from zero upward.
    pub struct Distribution {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The chance of each count, from zero up to the most that can be drawn; empty when there
        /// is a problem.
        pub chances: Vec<Exact>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A group of cards in a deck and how many of them a draw must hold.
    pub struct CardGroup {
        /// How many cards of the group the deck holds.
        pub size: u32,
        /// The fewest of them a draw must hold.
        pub at_least: u32,
        /// The most of them a draw may hold; absent when there is no most.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at_most: Option<u32>,
    }
}

record! {
    /// One look at an opening hand: how many cards are drawn, and the counts of wanted cards
    /// that are kept.
    #[cfg_attr(
        feature = "schema",
        derive(schemars::JsonSchema),
        schemars(deny_unknown_fields)
    )]
    pub struct Look {
        /// How many cards the look draws.
        pub cards: u32,
        /// The fewest wanted cards a hand is kept with.
        pub keep_at_least: u32,
        /// The most wanted cards a hand is kept with.
        pub keep_at_most: u32,
    }
}

record! {
    /// One look of a mulligan table: the chance of reaching it, of keeping at it, and of
    /// having kept by the end of it.
    pub struct Kept {
        /// The chance of reaching this look.
        pub reached: Exact,
        /// The chance of keeping at this look.
        pub kept: Exact,
        /// The chance of having kept at this look or an earlier one.
        pub kept_by_now: Exact,
    }
}

record! {
    /// The chance of keeping at each look of a mulligan rule.
    pub struct Mulligans {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// A row for each look of the rule, in order; empty when there is a problem.
        pub looks: Vec<Kept>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Identical resource sources in a deck, and the kinds of resource each can make.
    pub struct Source {
        /// The kinds of resource each of the sources can make.
        pub makes: Vec<String>,
        /// How many of these sources the deck holds.
        pub count: u32,
    }
}

record! {
    /// A symbol of a cost that can be paid in more than one way: one resource of any of its
    /// kinds, or instead a number of resources of any kind, or instead two life. Magic's
    /// hybrid symbols are written so, such as `{W/U}` and `{2/W}`, and its Phyrexian ones,
    /// such as `{W/P}` and `{W/U/P}`.
    pub struct Hybrid {
        /// The kinds any one of which pays the symbol, such as `W` and `U` for `{W/U}`.
        pub kinds: Vec<String>,
        /// How many resources of any kind pay the symbol instead, such as 2 for `{2/W}`; 0
        /// when none do.
        pub generic: u32,
        /// Whether two life pay the symbol instead, as for a Phyrexian symbol.
        pub life: bool,
    }
}

record! {
    /// A cost: resources of named kinds, a number payable with any kind, and the symbols
    /// that can be paid in more than one way.
    pub struct Cost {
        /// How many resources of each named kind the cost asks for.
        #[serde(serialize_with = "json::sorted")]
        pub kinds: HashMap<String, u32>,
        /// How many resources of any kind the cost asks for.
        pub generic: u32,
        /// The symbols that can be paid in more than one way, each once; empty when there
        /// are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub hybrid: Vec<Hybrid>,
    }
}

record! {
    /// A mana cost as it is written, read into the cost the castability calculation takes.
    pub struct ManaCost {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The cost, with each X counted as nothing; absent when the text cannot be read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub cost: Option<Cost>,
        /// How many X symbols the cost holds. A host that asks about a value of X adds that
        /// value this many times to the cost's generic part.
        pub x: u32,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Whether a cost can be paid from the sources among the cards seen.
    ///
    /// `castable` is the chance the sources seen can pay the cost. `enough_sources` is the
    /// chance of seeing as many sources as the fewest any way of paying the cost takes, of
    /// any kind. `given_enough` is the first divided by the second: the chance the kinds are
    /// right when the count is.
    pub struct Castability {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The chance the sources seen can pay the cost; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub castable: Option<Exact>,
        /// The chance of seeing enough sources, of any kind; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub enough_sources: Option<Exact>,
        /// `castable` over `enough_sources`; absent when there is a problem or the second is 0.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub given_enough: Option<Exact>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One row of a table, by its columns' names. A column with no value is left out.
    pub struct TableRow {
        /// The row's values by column name.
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
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// A row for each printing, with the fields a search reads.
        pub rows: Vec<Row>,
        /// Every name each item goes by, its own name first.
        pub names: Vec<NameRow>,
        /// The printings a set and number are matched by.
        pub products: Vec<ProductRow>,
        /// The ids of the items a list can be built from.
        pub collectible: Vec<String>,
    }
}

record! {
    /// A share of successes in a sample, with its interval and the method that gave it.
    ///
    /// `value` is `successes` divided by `n`. A sample of nothing has no value and no
    /// interval, since it estimates nothing; it is never a share of zero.
    pub struct Proportion {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// How many of the sample were successes.
        pub successes: u64,
        /// How many the sample holds.
        pub n: u64,
        /// `successes` divided by `n`; absent for a sample of nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub value: Option<f64>,
        /// The interval's lower end; absent for a sample of nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub interval_low: Option<f64>,
        /// The interval's upper end; absent for a sample of nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub interval_high: Option<f64>,
        /// The interval's confidence level, such as 0.95.
        pub level: f64,
        /// The method that gave the interval, such as `wilson`.
        pub method: String,
        /// The version of that method.
        pub method_version: String,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// One archetype's decided matches against another, counted from its own side. A drawn
    /// match is neither won nor lost, so it is not counted here.
    pub struct Matchup {
        /// The archetype played against.
        pub opponent: String,
        /// How many of the matches the archetype won.
        pub wins: u32,
        /// How many of the matches the archetype lost.
        pub losses: u32,
    }
}

record! {
    /// An archetype's weight in a field, such as its share of the lists in an event.
    pub struct FieldShare {
        /// The archetype.
        pub archetype: String,
        /// Its weight; only the weights' sizes against each other matter.
        pub weight: f64,
    }
}

record! {
    /// The match win rate an archetype can expect against a field, with its interval and the
    /// method that gave it.
    ///
    /// `value` weighs each matchup's win rate by its opponent's weight in the field, with the
    /// mirror at one half. Opponents never met are left out and the rest of the field weighed
    /// again, so `covered` says how much of the field the rate rests on. A field of which
    /// nothing is covered has no value and no interval.
    pub struct ExpectedWinRate {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// How many decided matches against the opponents weighed the rate rests on.
        pub n: u64,
        /// The expected win rate; absent when nothing of the field is covered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub value: Option<f64>,
        /// The interval's lower end; absent when nothing of the field is covered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub interval_low: Option<f64>,
        /// The interval's upper end; absent when nothing of the field is covered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub interval_high: Option<f64>,
        /// The share of the field's weight the rate rests on: the mirror and every opponent
        /// met, from 0 to 1.
        pub covered: f64,
        /// The interval's confidence level, such as 0.95.
        pub level: f64,
        /// The method that gave the interval, `percentile_bootstrap`.
        pub method: String,
        /// The version of that method, which names its replicates and its seed.
        pub method_version: String,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// How the bootstrap behind an expected win rate resamples, so that a page can say so
    /// without keeping its own copy: version 1 of the method.
    pub struct Bootstrap {
        /// The core's version.
        pub stamp: Stamp,
        /// How many times each matchup's matches are resampled.
        pub replicates: u32,
        /// Where the random numbers start, so the same matches always give the same interval.
        pub seed: u32,
    }
}

record! {
    /// One entry a text search reads, as its parts, the part a search weighs most first:
    /// a rules section's number, heading, and text, or a question and its answer.
    pub struct TextEntry {
        /// The entry's parts, the one weighed most first.
        pub parts: Vec<String>,
    }
}

record! {
    /// The entries a text search found, by their places in the entries searched, in the order
    /// they are shown.
    pub struct TextFound {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The places of the entries found, counted from zero, the first shown first.
        pub positions: Vec<u32>,
    }
}

record! {
    /// One zone of a list, such as its main deck: each card's name and its copies.
    pub struct Zone {
        /// Each card's copies, by the card's name.
        #[serde(serialize_with = "json::sorted")]
        pub cards: HashMap<String, u32>,
    }
}

record! {
    /// The swaps between every two of a set of lists, by their places in the set: a swap is
    /// one card out and one in.
    pub struct Swaps {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// A square table whose row `i` and column `j` hold the swaps between lists `i` and `j`;
        /// empty when there is a problem.
        pub swaps: Vec<Vec<u32>>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Copies of one card of a main deck, as a list's shape reads them: its type line, its
    /// mana value, and whether it is a basic land. A card the release lacks has no type line.
    pub struct ShapeCard {
        /// How many copies the main deck holds.
        pub count: u32,
        /// The card's type line; absent when the release lacks the card.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub type_line: Option<String>,
        /// The card's mana value.
        pub mana_value: f64,
        /// Whether the card is a basic land.
        pub basic: bool,
    }
}

record! {
    /// The share of a main deck's cards of one card type.
    pub struct TypeShare {
        /// The card type, in lower case, such as `creature`.
        pub card_type: String,
        /// The share of the main deck's cards of that type, from 0 to 1.
        pub share: f64,
    }
}

record! {
    /// How a list plays: the share of its spells at each mana value, the last share holding
    /// every higher one too, and the share of its cards of each card type.
    pub struct Shape {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The share of spells at each mana value from 0 to 7, the last holding every higher one.
        pub curve: Vec<f64>,
        /// The share of the cards of each card type, in the order the core counts them.
        pub types: Vec<TypeShare>,
    }
}

record! {
    /// How far apart two shapes are, or why they cannot be compared.
    pub struct Distance {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The length of the straight line between the shapes; absent when they cannot be compared.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub distance: Option<f64>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A text in one of the normal forms names are kept in: folded, a seed's, or a handle's.
    pub struct Normalized {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The text in its normal form.
        pub text: String,
    }
}

record! {
    /// The cards a player has seen by a turn.
    pub struct CardsSeen {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// How many cards the player has seen.
        pub cards: u32,
    }
}

record! {
    /// The errors in a search expression; none when it can be read.
    pub struct QueryCheck {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// What is wrong with the expression, as codes and where; empty when it can be read.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub errors: Vec<QueryError>,
    }
}

record! {
    /// A table of a round already played: two players, or one with a bye, and the games each
    /// won and the games drawn once the result is recorded. A player who is no longer known
    /// is none. Tables are given in the order of their rounds, so a player's first table is
    /// their first round.
    pub struct PlayedTable {
        /// The first player's id; absent when the player is no longer known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub first: Option<String>,
        /// The second player's id; absent for a bye, or when the player is no longer known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub second: Option<String>,
        /// The games the first player won; absent until the result is recorded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub first_wins: Option<u32>,
        /// The games the second player won; absent until the result is recorded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub second_wins: Option<u32>,
        /// The games drawn, unfinished games among them; 0 when none were or none is recorded.
        #[serde(default)]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub drawn_games: u32 = 0,
    }
}

record! {
    /// A player's place: points, the matches won, lost, and drawn, and the tiebreakers.
    pub struct Standing {
        /// The player's id.
        pub player: String,
        /// The player's place, from 1; players level on points and every tiebreaker share
        /// one, and are listed by id.
        pub place: u32,
        /// The player's points, as the game's scoring counts them.
        pub points: u32,
        /// How many matches the player won, byes among them.
        pub wins: u32,
        /// How many matches the player lost.
        pub losses: u32,
        /// How many matches the player drew.
        pub draws: u32,
        /// The value of each of the scoring's tiebreakers for the player, in its order, to
        /// nine decimal places.
        pub tiebreakers: Vec<f64>,
    }
}

record! {
    /// The players' places, best first.
    pub struct Standings {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// Each player's place, best first; empty when there is a problem.
        pub standings: Vec<Standing>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A table of a round to play: two players, or one with a bye.
    pub struct Pairing {
        /// The first player's id.
        pub first: String,
        /// The second player's id; absent for a bye.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub second: Option<String>,
    }
}

record! {
    /// The tables of the next round, in order.
    pub struct Round {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The round's tables, in order; empty when there is a problem.
        pub tables: Vec<Pairing>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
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

impl Normalized {
    /// Stamp a text in a normal form.
    pub fn new(text: String) -> Self {
        Self {
            stamp: Stamp::default(),
            text,
        }
    }
}

impl CardsSeen {
    /// Stamp a count of cards seen.
    pub fn new(cards: u32) -> Self {
        Self {
            stamp: Stamp::default(),
            cards,
        }
    }
}

impl QueryCheck {
    /// Stamp the errors found in a search expression.
    pub fn new(errors: Vec<QueryError>) -> Self {
        Self {
            stamp: Stamp::default(),
            errors,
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

impl Value {
    /// The value as text, when it is text or a number.
    pub fn as_text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Integer(number) => Some(number.to_string()),
            Self::Number(number) => Some(number.to_string()),
            Self::Boolean(_) | Self::Texts(_) | Self::Map(_) => None,
        }
    }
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
