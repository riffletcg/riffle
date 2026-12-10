//! The named rules a format can require beyond sizes, pools, and limits.
//!
//! A format reaches code only here, by name and with parameters, so a format a person
//! writes can ask for a rule and cannot add one.

use std::collections::BTreeSet;

use riffle_core_api::{Code, Problem, Value};

use crate::check::Judged;
use crate::format::Requirement;

/// A rule a format requires, with its parameters read.
#[derive(Debug)]
pub(crate) enum Rule {
    /// Every counting entry's values of `field` are among the values the entries of
    /// `section` hold between them: a commander's colour identity, a hero's classes.
    Identity { section: String, field: String },
}

/// Why a requirement could not be read.
pub(crate) enum Unreadable {
    /// This core has no rule of that name.
    Rule,
    /// The rule is known and its parameters are not what it takes.
    Params,
}

pub(crate) fn read(requirement: &Requirement) -> Result<Rule, Unreadable> {
    let param = |name: &str| {
        requirement
            .params
            .get(name)
            .cloned()
            .ok_or(Unreadable::Params)
    };
    match requirement.rule.as_str() {
        "identity" if requirement.params.len() == 2 => Ok(Rule::Identity {
            section: param("section")?,
            field: param("field")?,
        }),
        "identity" => Err(Unreadable::Params),
        _ => Err(Unreadable::Rule),
    }
}

impl Rule {
    pub(crate) fn apply(&self, entries: &[Judged], problems: &mut Vec<Problem>) {
        match self {
            Self::Identity { section, field } => {
                let values = |entry: &Judged| -> BTreeSet<String> {
                    match entry.row.fields.get(field) {
                        Some(Value::Texts(texts)) => texts.iter().cloned().collect(),
                        Some(Value::Text(text)) => BTreeSet::from([text.clone()]),
                        _ => BTreeSet::new(),
                    }
                };
                let leads = |entry: &&Judged| entry.top_section() == section;
                // With nothing in the section there is nothing to be outside of; the
                // section's own size says what is missing.
                if !entries.iter().any(|entry| leads(&entry)) {
                    return;
                }
                let allowed: BTreeSet<String> =
                    entries.iter().filter(leads).flat_map(values).collect();
                for entry in entries.iter().filter(|entry| entry.counts && !leads(entry)) {
                    let outside: Vec<String> =
                        values(entry).difference(&allowed).cloned().collect();
                    if !outside.is_empty() {
                        let params = [
                            ("name", entry.name().into()),
                            ("outside", outside.join(", ").into()),
                        ];
                        problems.push(Problem::new(
                            Code::CheckOutsideIdentity,
                            entry.path(),
                            &params,
                        ));
                    }
                }
            }
        }
    }
}
