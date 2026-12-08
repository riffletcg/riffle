//! A format written as data: the document, and reading it for the evaluator.

use std::collections::BTreeMap;

use riffle_core_api::{Code, Problem};
use riffle_core_query::{Query, parse};
use serde::{Deserialize, Serialize};

use crate::rules::{self, Rule};

/// The major version of the format definition this core reads.
pub const SCHEMA: u32 = 1;

/// A format definition, as its schema in `core/contracts/format/` describes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// The version of the schema the document is written in.
    pub schema: u32,
    /// The code of the game the format is for, whose search language its expressions use.
    pub game: String,
    /// The format's code, which is the key of an item's legality.
    pub format: String,
    /// The format's name.
    pub name: String,
    /// The version of the format document.
    pub version: String,
    /// Who wrote the format document.
    pub author: String,
    /// What kind of list the format is for.
    pub kind: Kind,
    /// The markets the format is played in, such as paper or arena.
    #[serde(default)]
    pub markets: Vec<String>,
    /// The edition of the rules whose points the format uses.
    #[serde(default)]
    pub edition: Option<String>,
    /// The sections of a list the format knows; entries in other sections are not judged.
    pub sections: Vec<Section>,
    /// What may be played; a format with no pool allows everything.
    #[serde(default)]
    pub pool: Option<Pool>,
    /// The limits on the entries of a list.
    #[serde(default)]
    pub limits: Vec<Limit>,
    /// Items that may not be played.
    #[serde(default)]
    pub banned: ItemSet,
    /// Items held to one copy.
    #[serde(default)]
    pub restricted: ItemSet,
    /// The named rules of the core the format asks for.
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// How a cube's packs are made.
    #[serde(default)]
    pub packs: Option<Packs>,
}

/// What kind of list a format is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A deck.
    Deck,
    /// An army.
    Army,
    /// A cube.
    Cube,
}

/// A named part of a list, its size, and whether its entries count toward limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// The section's name, as entries of a list name it.
    pub name: String,
    /// The fewest copies the section may hold in all.
    #[serde(default)]
    pub min: u32,
    /// The most copies the section may hold in all; with none, no upper bound.
    #[serde(default)]
    pub max: Option<u32>,
    /// Whether the section's entries count toward the limits.
    #[serde(default = "yes")]
    pub counts: bool,
}

fn yes() -> bool {
    true
}

/// Which items a format allows: those a search expression matches and those added, less
/// those removed. With no expression, only what is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    /// A search expression in the game's search language; written `where` in the document.
    #[serde(default, rename = "where")]
    pub filter: Option<String>,
    /// Items allowed whether or not the expression matches them.
    #[serde(default)]
    pub add: Vec<String>,
    /// Items not allowed, even when matched or added.
    #[serde(default)]
    pub remove: Vec<String>,
}

/// A limit on the entries a search expression matches; with no expression, on all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "limit", rename_all = "snake_case", deny_unknown_fields)]
pub enum Limit {
    /// At most `max` copies of one item, or of the items that share the field `by`.
    Copies {
        /// The most copies allowed.
        max: u32,
        /// A search expression in the game's search language; written `where` in the document.
        #[serde(default, rename = "where")]
        filter: Option<String>,
        /// The field whose value groups items for counting; with none, each item counts alone.
        #[serde(default)]
        by: Option<String>,
    },
    /// Between `min` and `max` copies in all.
    Count {
        /// A search expression in the game's search language; written `where` in the document.
        #[serde(default, rename = "where")]
        filter: Option<String>,
        /// The fewest copies allowed; with none, zero.
        #[serde(default)]
        min: Option<u32>,
        /// The most copies allowed; with none, no upper bound.
        #[serde(default)]
        max: Option<u32>,
    },
    /// Between `min` and `max` points in all.
    Points {
        /// A search expression in the game's search language; written `where` in the document.
        #[serde(default, rename = "where")]
        filter: Option<String>,
        /// The fewest points allowed; with none, zero.
        #[serde(default)]
        min: Option<u32>,
        /// The most points allowed; with none, no upper bound.
        #[serde(default)]
        max: Option<u32>,
    },
}

impl Limit {
    /// The expression that says which entries the limit is about.
    pub fn filter(&self) -> Option<&str> {
        let (Self::Copies { filter, .. }
        | Self::Count { filter, .. }
        | Self::Points { filter, .. }) = self;
        filter.as_deref()
    }
}

/// A banned or restricted list: explicit items, or each item's status in the release.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ItemSet {
    /// Each item's status in the format and market, taken from the release.
    From(Source),
    /// The items, written out.
    Items(Vec<String>),
}

impl Default for ItemSet {
    fn default() -> Self {
        Self::Items(Vec::new())
    }
}

/// Where a banned or restricted list comes from when it is not written out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The legalities the release records for each item; written `"legalities"` in the document.
    Legalities,
}

/// A named rule the core provides, with its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// The rule's name.
    pub rule: String,
    /// The rule's parameters, by name.
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

/// A cube's pack recipe. The evaluator carries it and does not read it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packs {
    /// The sets of items the slots draw from.
    pub sheets: Vec<Sheet>,
    /// The groups of cards a pack is made of.
    pub slots: Vec<Slot>,
    /// The items exchanged, when drafted, for a draw from a sheet.
    #[serde(default)]
    pub vouchers: Vec<Voucher>,
}

/// A named set of a cube's items that a pack slot draws from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    /// The sheet's name, as slots and vouchers name it.
    pub name: String,
    /// A search expression in the game's search language; written `where` in the document.
    #[serde(default, rename = "where")]
    pub filter: Option<String>,
    /// Items on the sheet, written out.
    #[serde(default)]
    pub items: Vec<String>,
}

/// Cards of a pack that are drawn the same way: how many, and from which sheets at what
/// weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// How many cards the slot puts in a pack.
    pub count: u32,
    /// The sheets the slot draws from, each with its weight.
    pub sheets: Vec<Weighted>,
}

/// A sheet a slot draws from, and its weight among the slot's sheets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weighted {
    /// The name of the sheet.
    pub sheet: String,
    /// The sheet's weight.
    pub weight: u32,
}

/// An item that, drafted, is exchanged for a draw from a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voucher {
    /// The item that is exchanged.
    pub item: String,
    /// The name of the sheet it is exchanged for a draw from.
    pub opens: String,
}

/// A format with its expressions parsed, ready to judge lists.
#[derive(Debug)]
pub struct Prepared {
    /// The format as read.
    pub format: Format,
    pub(crate) pool: Option<Query>,
    pub(crate) limits: Vec<Option<Query>>,
    pub(crate) rules: Vec<Rule>,
}

/// Read a format document.
///
/// A document this core is too old for (a newer schema, a part or a rule or a search field
/// it does not know) fails with `update_required`; a document that is wrong fails with
/// `format.invalid`. Either way the path says where.
pub fn read(document: &str) -> Result<Prepared, Problem> {
    let invalid = |path: String| Problem::new(Code::FormatInvalid, path, &[]);
    let update = |path: String, what: &str, name: &str| {
        Problem::new(
            Code::UpdateRequired,
            path,
            &[("what", what.into()), ("name", name.into())],
        )
    };
    let value: serde_json::Value =
        serde_json::from_str(document).map_err(|_| invalid(String::new()))?;
    match value.get("schema").and_then(serde_json::Value::as_u64) {
        Some(schema) if schema > u64::from(SCHEMA) => {
            return Err(update("/schema".to_owned(), "schema", &schema.to_string()));
        }
        _ => {}
    }
    let format: Format = serde_path_to_error::deserialize(value).map_err(|error| {
        let path = pointer(error.path());
        // A part this core does not know may be a rule it would have to apply.
        let message = error.inner().to_string();
        match message
            .strip_prefix("unknown field `")
            .or_else(|| message.strip_prefix("unknown variant `"))
        {
            Some(rest) => update(path, "part", rest.split('`').next().unwrap_or("")),
            None => invalid(path),
        }
    })?;
    if format.schema != SCHEMA {
        return Err(invalid("/schema".to_owned()));
    }
    let mut named = Vec::new();
    for (at, requirement) in format.requires.iter().enumerate() {
        named.push(match rules::read(requirement) {
            Ok(rule) => rule,
            Err(rules::Unreadable::Rule) => {
                return Err(update(
                    format!("/requires/{at}/rule"),
                    "rule",
                    &requirement.rule,
                ));
            }
            Err(rules::Unreadable::Params) => {
                return Err(invalid(format!("/requires/{at}/params")));
            }
        });
    }
    let expression = |text: Option<&str>, path: String| -> Result<Option<Query>, Problem> {
        let Some(text) = text else { return Ok(None) };
        parse(&format.game, text).map(Some).map_err(|errors| {
            let unknown = errors.iter().find(|error| {
                [
                    Code::QueryUnknownField.as_str(),
                    Code::QueryUnknownGame.as_str(),
                ]
                .contains(&error.code.as_str())
            });
            match unknown {
                Some(_) => update(path, "search", text),
                None => invalid(path),
            }
        })
    };
    let pool = format.pool.as_ref().and_then(|pool| pool.filter.as_deref());
    let pool = expression(pool, "/pool/where".to_owned())?;
    let limits = format.limits.iter().enumerate();
    let limits =
        limits.map(|(at, limit)| expression(limit.filter(), format!("/limits/{at}/where")));
    let limits = limits.collect::<Result<_, _>>()?;
    Ok(Prepared {
        format,
        pool,
        limits,
        rules: named,
    })
}

/// A serde path as a JSON Pointer.
fn pointer(path: &serde_path_to_error::Path) -> String {
    use serde_path_to_error::Segment;
    let mut pointer = String::new();
    for segment in path.iter() {
        match segment {
            Segment::Seq { index } => pointer.push_str(&format!("/{index}")),
            Segment::Map { key } | Segment::Enum { variant: key } => {
                pointer.push_str(&format!("/{key}"))
            }
            Segment::Unknown => {}
        }
    }
    pointer
}
