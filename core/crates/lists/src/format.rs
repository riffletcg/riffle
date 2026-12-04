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
    pub schema: u32,
    pub game: String,
    pub format: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub kind: Kind,
    #[serde(default)]
    pub markets: Vec<String>,
    #[serde(default)]
    pub edition: Option<String>,
    pub sections: Vec<Section>,
    /// What may be played; a format with no pool allows everything.
    #[serde(default)]
    pub pool: Option<Pool>,
    #[serde(default)]
    pub limits: Vec<Limit>,
    #[serde(default)]
    pub banned: ItemSet,
    #[serde(default)]
    pub restricted: ItemSet,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub packs: Option<Packs>,
}

/// What kind of list a format is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Deck,
    Army,
    Cube,
}

/// A named part of a list, its size, and whether its entries count toward limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub name: String,
    #[serde(default)]
    pub min: u32,
    #[serde(default)]
    pub max: Option<u32>,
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
    #[serde(default, rename = "where")]
    pub filter: Option<String>,
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
}

/// A limit on the entries a search expression matches; with no expression, on all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "limit", rename_all = "snake_case", deny_unknown_fields)]
pub enum Limit {
    /// At most `max` copies of one item, or of the items that share the field `by`.
    Copies {
        max: u32,
        #[serde(default, rename = "where")]
        filter: Option<String>,
        #[serde(default)]
        by: Option<String>,
    },
    /// Between `min` and `max` copies in all.
    Count {
        #[serde(default, rename = "where")]
        filter: Option<String>,
        #[serde(default)]
        min: Option<u32>,
        #[serde(default)]
        max: Option<u32>,
    },
    /// Between `min` and `max` points in all.
    Points {
        #[serde(default, rename = "where")]
        filter: Option<String>,
        #[serde(default)]
        min: Option<u32>,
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
    From(Source),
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
    Legalities,
}

/// A named rule the core provides, with its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub rule: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

/// A cube's pack recipe. The evaluator carries it and does not read it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packs {
    pub sheets: Vec<Sheet>,
    pub slots: Vec<Slot>,
    #[serde(default)]
    pub vouchers: Vec<Voucher>,
}

/// A named set of a cube's items that a pack slot draws from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    pub name: String,
    #[serde(default, rename = "where")]
    pub filter: Option<String>,
    #[serde(default)]
    pub items: Vec<String>,
}

/// Cards of a pack that are drawn the same way: how many, and from which sheets at what
/// weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub count: u32,
    pub sheets: Vec<Weighted>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weighted {
    pub sheet: String,
    pub weight: u32,
}

/// An item that, drafted, is exchanged for a draw from a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voucher {
    pub item: String,
    pub opens: String,
}

/// A format with its expressions parsed, ready to judge lists.
#[derive(Debug)]
pub struct Prepared {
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
