//! The evaluator: a resolved list against a format definition and the rows of a release.

use std::collections::{BTreeMap, HashMap};

use riffle_core_api::{
    Check, Code, Problem, ResolvedEntry, ResolvedList, Row, Stamp, Value, Verdict,
};
use riffle_core_query::Query;

use crate::format::{ItemSet, Limit, Prepared, Source, read};

/// An entry of a section the format defines, with the row its expressions are evaluated on:
/// the item's fields, the entry's section and each section above it, and its count.
pub(crate) struct Judged<'a> {
    at: usize,
    resolved: &'a ResolvedEntry,
    pub(crate) row: Row,
    pub(crate) counts: bool,
}

impl Judged<'_> {
    pub(crate) fn name(&self) -> &str {
        &self.resolved.entry.name
    }

    pub(crate) fn path(&self) -> String {
        format!("/entries/{}", self.at)
    }

    pub(crate) fn top_section(&self) -> &str {
        top(&self.resolved.entry.section)
    }

    fn count(&self) -> u64 {
        u64::from(self.resolved.entry.count)
    }

    fn fits(&self, filter: Option<&Query>) -> bool {
        filter.is_none_or(|query| query.matches(&self.row))
    }
}

fn top(section: &str) -> &str {
    section.split('/').next().unwrap_or(section)
}

/// Check a resolved list against a format document, in one market, with the release's rows
/// for the list's items.
///
/// The verdict is `not_checked` whenever the core cannot judge: a document it cannot read or
/// is too old for, or a list of another game. Entries in sections the format does not define
/// are the list's own and are not judged.
pub fn check(
    list: &ResolvedList,
    document: &str,
    items: &[Row],
    market: &str,
    release: Option<String>,
) -> Check {
    let (format, verdict, problems) = match read(document) {
        Ok(prepared) if prepared.format.game != list.game => {
            let params = [
                ("game", list.game.as_str().into()),
                ("format_game", prepared.format.game.as_str().into()),
            ];
            let problem = Problem::new(Code::FormatWrongGame, "/game", &params);
            (prepared.format.format, Verdict::NotChecked, vec![problem])
        }
        Ok(prepared) => {
            let problems = judge(list, &prepared, items, market);
            let legal = problems
                .iter()
                .all(|problem| problem.severity != riffle_core_api::Severity::Error);
            let verdict = if legal {
                Verdict::Legal
            } else {
                Verdict::NotLegal
            };
            (prepared.format.format.clone(), verdict, problems)
        }
        Err(problem) => (String::new(), Verdict::NotChecked, vec![problem]),
    };
    Check {
        stamp: Stamp::new(release),
        game: list.game.clone(),
        format,
        market: market.to_owned(),
        verdict,
        problems,
    }
}

fn judge(list: &ResolvedList, prepared: &Prepared, items: &[Row], market: &str) -> Vec<Problem> {
    let format = &prepared.format;
    let rows: HashMap<&str, &Row> = items.iter().map(|row| (row.id.as_str(), row)).collect();
    let mut problems = Vec::new();
    let mut entries = Vec::new();
    for (at, resolved) in list.entries.iter().enumerate() {
        let section = format
            .sections
            .iter()
            .find(|section| section.name == top(&resolved.entry.section));
        if let Some(section) = section {
            let name = [("name", resolved.entry.name.as_str().into())];
            let path = format!("/entries/{at}");
            match resolved.item_id.as_deref().map(|id| rows.get(id)) {
                None => problems.push(Problem::new(Code::CheckUnresolved, path, &name)),
                Some(None) => problems.push(Problem::new(Code::CheckItemMissing, path, &name)),
                Some(Some(item)) => entries.push(Judged {
                    at,
                    resolved,
                    row: entry_row(item, resolved),
                    counts: section.counts,
                }),
            }
        }
    }

    for (at, section) in format.sections.iter().enumerate() {
        let inside = list
            .entries
            .iter()
            .filter(|resolved| top(&resolved.entry.section) == section.name);
        let count: u64 = inside.map(|resolved| u64::from(resolved.entry.count)).sum();
        between(
            Total {
                counted: "count",
                total: count,
            },
            (section.min, section.max),
            (Code::CheckSectionTooSmall, Code::CheckSectionTooLarge),
            &[("section", section.name.as_str().into())],
            &format!("/sections/{at}"),
            &mut problems,
        );
    }

    if let Some(pool) = &format.pool {
        let search = prepared.pool.as_ref();
        for entry in &entries {
            let id = &entry.row.id;
            let allowed =
                search.is_some_and(|query| query.matches(&entry.row)) || pool.add.contains(id);
            if !allowed || pool.remove.contains(id) {
                let name = [("name", entry.name().into())];
                problems.push(Problem::new(Code::CheckOutsidePool, entry.path(), &name));
            }
        }
    }
    statuses(prepared, &entries, market, &mut problems);
    for (at, limit) in format.limits.iter().enumerate() {
        let matching: Vec<&Judged> = entries
            .iter()
            .filter(|entry| entry.counts && entry.fits(prepared.limits[at].as_ref()))
            .collect();
        apply_limit(
            limit,
            &matching,
            format.edition.as_deref(),
            &format!("/limits/{at}"),
            &mut problems,
        );
    }
    for rule in &prepared.rules {
        rule.apply(&entries, &mut problems);
    }
    problems
}

/// The row an entry's expressions see.
fn entry_row(item: &Row, resolved: &ResolvedEntry) -> Row {
    let mut row = item.clone();
    let section = &resolved.entry.section;
    let ancestors = section
        .match_indices('/')
        .map(|(at, _)| &section[..at])
        .chain([section.as_str()]);
    row.fields.insert(
        "section".to_owned(),
        Value::Texts(ancestors.map(str::to_owned).collect()),
    );
    row.fields
        .insert("count".to_owned(), resolved.entry.count.into());
    row
}

/// A total and the name of the parameter that carries it.
struct Total {
    counted: &'static str,
    total: u64,
}

/// Report a total below a minimum or above a maximum, with the code for each side and the
/// parameters that say what was totalled.
fn between(
    total: Total,
    (min, max): (u32, Option<u32>),
    (too_low, too_high): (Code, Code),
    about: &[(&str, Value)],
    path: &str,
    problems: &mut Vec<Problem>,
) {
    let mut report = |code: Code, bound_name: &str, bound: u32| {
        let mut params = about.to_vec();
        params.extend([
            (total.counted, total.total.into()),
            (bound_name, bound.into()),
        ]);
        problems.push(Problem::new(code, path, &params));
    };
    if total.total < u64::from(min) {
        report(too_low, "minimum", min);
    }
    if let Some(max) = max.filter(|max| total.total > u64::from(*max)) {
        report(too_high, "maximum", max);
    }
}

/// Banned, restricted, and not-legal items, from explicit lists or from each item's status
/// in the format and market.
fn statuses(prepared: &Prepared, entries: &[Judged], market: &str, problems: &mut Vec<Problem>) {
    let format = &prepared.format;
    let mut copies: BTreeMap<&str, (u64, &Judged)> = BTreeMap::new();
    for entry in entries {
        copies.entry(entry.row.id.as_str()).or_insert((0, entry)).0 += entry.count();
    }
    for (id, (count, entry)) in copies {
        let status = match entry.row.fields.get("legalities") {
            Some(Value::Map(legalities)) => {
                let by_market = legalities.get(&format!("{}@{market}", format.format));
                by_market
                    .or_else(|| legalities.get(&format.format))
                    .map(String::as_str)
            }
            _ => None,
        };
        let place = [
            ("format", format.format.as_str().into()),
            ("market", market.into()),
        ];
        let named = |code| {
            let mut params = vec![("name", entry.name().into())];
            params.extend(place.iter().cloned());
            Problem::new(code, entry.path(), &params)
        };
        let listed = |set: &ItemSet| matches!(set, ItemSet::Items(items) if items.iter().any(|item| item == id));
        let from_release = |set: &ItemSet| *set == ItemSet::From(Source::Legalities);
        if listed(&format.banned) {
            problems.push(named(Code::CheckBanned));
        } else if from_release(&format.banned) {
            match status {
                Some("legal" | "restricted") => {}
                Some("banned") => problems.push(named(Code::CheckBanned)),
                Some(_) => problems.push(named(Code::CheckNotLegal)),
                None => problems.push(named(Code::CheckLegalityUnknown)),
            }
        }
        let restricted = listed(&format.restricted)
            || (from_release(&format.restricted) && status == Some("restricted"));
        if restricted && count > 1 {
            let params = [("name", entry.name().into()), ("count", count.into())];
            problems.push(Problem::new(Code::CheckRestricted, entry.path(), &params));
        }
    }
}

fn apply_limit(
    limit: &Limit,
    entries: &[&Judged],
    edition: Option<&str>,
    path: &str,
    problems: &mut Vec<Problem>,
) {
    // A limit with no expression is about the whole list.
    let scope = if limit.filter().is_some() {
        "search"
    } else {
        "list"
    };
    let about = [
        ("scope", scope.into()),
        ("what", limit.filter().unwrap_or("").into()),
    ];
    match limit {
        Limit::Copies { max, by, .. } => {
            let mut groups: BTreeMap<String, (u64, &Judged)> = BTreeMap::new();
            for entry in entries {
                let key = match by.as_deref().map(|field| entry.row.fields.get(field)) {
                    Some(Some(Value::Text(text))) => text.clone(),
                    _ => entry.row.id.clone(),
                };
                groups.entry(key).or_insert((0, entry)).0 += entry.count();
            }
            for (count, entry) in groups
                .into_values()
                .filter(|(count, _)| *count > u64::from(*max))
            {
                let params = [
                    ("name", entry.name().into()),
                    ("count", count.into()),
                    ("maximum", (*max).into()),
                ];
                problems.push(Problem::new(
                    Code::CheckTooManyCopies,
                    entry.path(),
                    &params,
                ));
            }
        }
        Limit::Count { min, max, .. } => {
            let total = entries.iter().map(|entry| entry.count()).sum();
            between(
                Total {
                    counted: "count",
                    total,
                },
                (min.unwrap_or(0), *max),
                (Code::CheckTooFew, Code::CheckTooMany),
                &about,
                path,
                problems,
            );
        }
        Limit::Points { min, max, .. } => {
            let mut total = 0;
            for entry in entries {
                match points(&entry.row, edition) {
                    Some(each) => total += each * entry.count(),
                    None => {
                        let params = [("name", entry.name().into())];
                        problems.push(Problem::new(
                            Code::CheckPointsUnknown,
                            entry.path(),
                            &params,
                        ));
                    }
                }
            }
            between(
                Total {
                    counted: "points",
                    total,
                },
                (min.unwrap_or(0), *max),
                (Code::CheckTooFewPoints, Code::CheckTooManyPoints),
                &about,
                path,
                problems,
            );
        }
    }
}

/// An item's points: a number, or a number per rules edition.
fn points(row: &Row, edition: Option<&str>) -> Option<u64> {
    match row.fields.get("points")? {
        Value::Integer(points) => u64::try_from(*points).ok(),
        Value::Map(by_edition) => by_edition.get(edition?)?.parse().ok(),
        _ => None,
    }
}
