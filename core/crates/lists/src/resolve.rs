//! Lines to items and products: by an identifier the host holds, by set and number, or by
//! name, in that order.

use std::collections::{BTreeMap, HashMap};

use riffle_core_api::{
    Alternative, Code, Entry, How, ListText, NameRow, Problem, ProductRow, ResolvedEntry,
    ResolvedList, Stamp,
};
use riffle_core_names::fold;

/// Match each entry of a list against the names and products of a release.
///
/// The host brings the rows: every name an item goes by, and the products a line can be
/// pinned to. A line that fits no item, or more than one, stays unresolved and gets a
/// problem; a printing that cannot be found falls back to the name, with a warning.
pub fn resolve(
    list: &ListText,
    names: &[NameRow],
    products: &[ProductRow],
    release: Option<String>,
) -> ResolvedList {
    let index = Index::new(names, products);
    let mut problems = list.problems.clone();
    let entries = list.entries.iter().enumerate();
    let entries =
        entries.map(|(at, entry)| index.entry(entry, &format!("/entries/{at}"), &mut problems));
    ResolvedList {
        stamp: Stamp::new(release),
        game: list.game.clone(),
        entries: entries.collect(),
        problems,
    }
}

struct Index<'a> {
    /// Items by folded name, each with the name as the release writes it.
    by_name: HashMap<String, Vec<&'a NameRow>>,
    names_of: HashMap<&'a str, Vec<String>>,
    by_place: HashMap<(String, String), &'a ProductRow>,
    by_external_id: HashMap<&'a str, &'a ProductRow>,
}

impl<'a> Index<'a> {
    fn new(names: &'a [NameRow], products: &'a [ProductRow]) -> Self {
        let mut index = Self {
            by_name: HashMap::new(),
            names_of: HashMap::new(),
            by_place: HashMap::new(),
            by_external_id: HashMap::new(),
        };
        for row in names {
            let folded = fold(&row.name);
            index
                .names_of
                .entry(&row.item_id)
                .or_default()
                .push(folded.clone());
            index.by_name.entry(folded).or_default().push(row);
        }
        for row in products {
            index
                .by_place
                .insert(place(&row.set_code, &row.collector_number), row);
            for id in &row.external_ids {
                index.by_external_id.insert(id, row);
            }
        }
        index
    }

    fn entry(&self, entry: &Entry, path: &str, problems: &mut Vec<Problem>) -> ResolvedEntry {
        let mut resolved = ResolvedEntry {
            entry: entry.clone(),
            item_id: None,
            product_id: None,
            how: None,
            alternatives: Vec::new(),
        };
        let mut pin = |product: &ProductRow, how| {
            resolved.item_id = Some(product.item_id.clone());
            resolved.product_id = Some(product.product_id.clone());
            resolved.how = Some(how);
        };
        if let Some(id) = &entry.external_id {
            match self.by_external_id.get(id.as_str()) {
                Some(product) => {
                    pin(product, How::ExternalId);
                    return resolved;
                }
                None => {
                    let params = [("external_id", id.as_str().into())];
                    problems.push(Problem::new(Code::ListExternalIdUnknown, path, &params));
                }
            }
        }
        if let (Some(set), Some(number)) = (&entry.set_code, &entry.collector_number) {
            let params = [
                ("name", entry.name.as_str().into()),
                ("set_code", set.as_str().into()),
                ("collector_number", number.as_str().into()),
            ];
            match self.by_place.get(&place(set, number)) {
                Some(product) if self.goes_by(&product.item_id, &entry.name) => {
                    pin(product, How::SetAndNumber);
                    return resolved;
                }
                Some(_) => problems.push(Problem::new(Code::ListPrintingMismatch, path, &params)),
                None => problems.push(Problem::new(Code::ListPrintingUnknown, path, &params)),
            }
        }
        self.by_name(entry, &mut resolved, path, problems);
        resolved
    }

    fn by_name(
        &self,
        entry: &Entry,
        resolved: &mut ResolvedEntry,
        path: &str,
        problems: &mut Vec<Problem>,
    ) {
        let mut items = self.named(&entry.name, entry.qualifier.as_deref());
        // A set in parentheses with no number may be part of the name, as in "Name (Used)".
        if let (true, Some(set), None) =
            (items.is_empty(), &entry.set_code, &entry.collector_number)
        {
            items = self.named(
                &format!("{} ({set})", entry.name),
                entry.qualifier.as_deref(),
            );
        }
        let name = ("name", entry.name.as_str().into());
        match items.len() {
            0 => problems.push(Problem::new(Code::ListNameUnknown, path, &[name])),
            1 => {
                resolved.item_id = items.into_keys().next().map(str::to_owned);
                resolved.how = Some(How::Name);
            }
            count => {
                let count = ("count", u64::try_from(count).unwrap_or(u64::MAX).into());
                problems.push(Problem::new(Code::ListNameAmbiguous, path, &[name, count]));
                resolved.alternatives = items
                    .into_iter()
                    .map(|(item_id, name)| Alternative {
                        item_id: item_id.to_owned(),
                        name: name.to_owned(),
                    })
                    .collect();
            }
        }
    }

    /// The items a name means, in order of their ids, each with the name as written in the
    /// release. A qualifier on the line keeps only the items that carry it.
    fn named(&self, name: &str, qualifier: Option<&str>) -> BTreeMap<&'a str, &'a str> {
        let rows = self.by_name.get(&fold(name)).map_or(&[][..], Vec::as_slice);
        let fits = |row: &&&NameRow| {
            qualifier.is_none_or(|wanted| row.qualifier.as_deref().map(fold) == Some(fold(wanted)))
        };
        rows.iter()
            .filter(fits)
            .map(|row| (row.item_id.as_str(), row.name.as_str()))
            .collect()
    }

    /// Whether an item goes by a name. An item the host gave no names for is taken at the
    /// product's word.
    fn goes_by(&self, item_id: &str, name: &str) -> bool {
        self.names_of
            .get(item_id)
            .is_none_or(|names| names.contains(&fold(name)))
    }
}

fn place(set_code: &str, collector_number: &str) -> (String, String) {
    (fold(set_code), fold(collector_number))
}
