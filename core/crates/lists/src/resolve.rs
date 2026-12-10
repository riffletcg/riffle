//! Lines to items and products: by an identifier the host holds, by set and number (with the
//! edition and art variation a line names), or by name, in that order.

use std::collections::{BTreeMap, HashMap, HashSet};

use riffle_core_api::{
    Alternative, Code, Entry, How, ListText, NameRow, Problem, ProductRow, ResolvedEntry,
    ResolvedList, Stamp,
};
use riffle_core_names::fold;

/// Match each entry of a list against the names and products of a release.
///
/// The host brings the rows: every name an item goes by, and the products a line can be
/// pinned to. A line that fits no item, or more than one, stays unresolved and gets a
/// problem; a line that fits several printings of one item is matched to the item, with the
/// printings as its alternatives and a warning; a line whose edition the release lacks is
/// matched the same way to the item printed at its set and number in other editions; and a
/// printing that cannot be found otherwise falls back to the name, with a warning.
pub fn resolve(
    list: &ListText,
    names: &[NameRow],
    products: &[ProductRow],
    release: Option<String>,
) -> ResolvedList {
    Resolver::new(names, products).resolve(list, release)
}

/// The names and products of a release made ready once, to match any number of lists
/// against.
///
/// Building it reads every name and product, which is most of the work of matching a list
/// against a whole release; matching a list then reads only what its lines name. Each list
/// is matched as [`resolve`] matches it against the same names and products, which builds
/// one and asks it once. It holds the rows as it is given them: borrowed, or shared with
/// whoever else keeps them, such as a search index.
#[derive(Clone, Debug)]
pub struct Resolver<N, P> {
    names: N,
    products: P,
    /// Names by folded name, by their places in the names.
    by_name: HashMap<String, Vec<usize>>,
    /// Each item's names, folded.
    names_of: HashMap<String, Vec<String>>,
    /// Products by folded set and number, by their places in the products; several when a
    /// game prints one number in several editions or art variations.
    by_place: HashMap<(String, String), Vec<usize>>,
    by_external_id: HashMap<String, usize>,
}

impl<N: AsRef<[NameRow]>, P: AsRef<[ProductRow]>> Resolver<N, P> {
    /// Make every name and product given ready to match lists against.
    pub fn new(names: N, products: P) -> Self {
        Self::keeping(names, products, |_| true)
    }

    /// Make ready only the names and products of the items named, such as those a list can
    /// be built from: what [`Resolver::new`] makes of those rows alone.
    pub fn of_items(names: N, products: P, items: &[String]) -> Self {
        let items: HashSet<&str> = items.iter().map(String::as_str).collect();
        Self::keeping(names, products, |item| items.contains(item))
    }

    fn keeping(names: N, products: P, kept: impl Fn(&str) -> bool) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut names_of: HashMap<String, Vec<String>> = HashMap::new();
        for (at, row) in names.as_ref().iter().enumerate() {
            if kept(&row.item_id) {
                let folded = fold(&row.name);
                (names_of.entry(row.item_id.clone()).or_default()).push(folded.clone());
                by_name.entry(folded).or_default().push(at);
            }
        }
        let mut by_place: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let mut by_external_id = HashMap::new();
        for (at, row) in products.as_ref().iter().enumerate() {
            if kept(&row.item_id) {
                let place = place(&row.set_code, &row.collector_number);
                by_place.entry(place).or_default().push(at);
                for id in &row.external_ids {
                    by_external_id.insert(id.clone(), at);
                }
            }
        }
        Self {
            names,
            products,
            by_name,
            names_of,
            by_place,
            by_external_id,
        }
    }

    /// Every product given, those of items left out among them.
    pub fn products(&self) -> &[ProductRow] {
        self.products.as_ref()
    }

    /// The same resolver with the names and products of the items given left out, so that
    /// a line that fit them and one other item matches that item.
    pub fn leaving_out(&self, items: &[String]) -> Self
    where
        N: Clone,
        P: Clone,
    {
        let items: HashSet<&str> = items.iter().map(String::as_str).collect();
        let mut kept = self.clone();
        let (names, products) = (self.names.as_ref(), self.products.as_ref());
        kept.by_name.retain(|_, places| {
            places.retain(|at| !items.contains(names[*at].item_id.as_str()));
            !places.is_empty()
        });
        kept.names_of
            .retain(|item, _| !items.contains(item.as_str()));
        kept.by_place.retain(|_, places| {
            places.retain(|at| !items.contains(products[*at].item_id.as_str()));
            !places.is_empty()
        });
        (kept.by_external_id).retain(|_, at| !items.contains(products[*at].item_id.as_str()));
        kept
    }

    /// Match each entry of a list, as [`resolve`] does.
    pub fn resolve(&self, list: &ListText, release: Option<String>) -> ResolvedList {
        let mut problems = list.problems.clone();
        let entries = list.entries.iter().enumerate();
        let entries =
            entries.map(|(at, entry)| self.entry(entry, &format!("/entries/{at}"), &mut problems));
        ResolvedList {
            stamp: Stamp::new(release),
            game: list.game.clone(),
            entries: entries.collect(),
            problems,
        }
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
            match self.by_external_id.get(id) {
                Some(&at) => {
                    pin(&self.products.as_ref()[at], How::ExternalId);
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
            let fits = self.printings(entry, set, number);
            let named: Vec<&ProductRow> = (fits.iter().copied())
                .filter(|product| self.goes_by(&product.item_id, &entry.name))
                .collect();
            match named.as_slice() {
                [product] => {
                    pin(product, How::SetAndNumber);
                    return resolved;
                }
                [] if fits.is_empty() => {
                    if let Some(edition) = &entry.edition
                        && self.of_another_edition(entry, set, number, &mut resolved)
                    {
                        let params = [&params[..], &[("edition", edition.as_str().into())]];
                        let code = Code::ListEditionUnknown;
                        problems.push(Problem::new(code, path, &params.concat()));
                        return resolved;
                    }
                    problems.push(Problem::new(Code::ListPrintingUnknown, path, &params));
                }
                [] => problems.push(Problem::new(Code::ListPrintingMismatch, path, &params)),
                [first, rest @ ..] if rest.iter().all(|other| other.item_id == first.item_id) => {
                    let count = u64::try_from(named.len()).unwrap_or(u64::MAX);
                    let params = [&params[..], &[("count", count.into())]].concat();
                    problems.push(Problem::new(Code::ListPrintingAmbiguous, path, &params));
                    resolved.item_id = Some(first.item_id.clone());
                    resolved.how = Some(How::SetAndNumber);
                    resolved.alternatives = self.alternatives(entry, &named);
                    return resolved;
                }
                // Items of one name that share a set and number are told apart by name below.
                _ => {}
            }
        }
        self.by_name(entry, &mut resolved, path, problems);
        resolved
    }

    /// Match a line whose edition the release lacks at its set and number to the one card
    /// that its other printings there are, with those printings as alternatives; whether it
    /// could be.
    fn of_another_edition(
        &self,
        entry: &Entry,
        set: &str,
        number: &str,
        resolved: &mut ResolvedEntry,
    ) -> bool {
        let any_edition = Entry {
            edition: None,
            ..entry.clone()
        };
        let named: Vec<&ProductRow> = (self.printings(&any_edition, set, number).into_iter())
            .filter(|product| self.goes_by(&product.item_id, &entry.name))
            .collect();
        match named.split_first() {
            Some((first, rest)) if rest.iter().all(|other| other.item_id == first.item_id) => {
                resolved.item_id = Some(first.item_id.clone());
                resolved.how = Some(How::SetAndNumber);
                resolved.alternatives = self.alternatives(entry, &named);
                true
            }
            _ => false,
        }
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
                        product_id: None,
                    })
                    .collect();
            }
        }
    }

    /// The products at a set and number that fit the edition and art variation a line names.
    fn printings(&self, entry: &Entry, set: &str, number: &str) -> Vec<&ProductRow> {
        let at = self.by_place.get(&place(set, number));
        let products = at.map_or(&[][..], Vec::as_slice).iter();
        let products = products.map(|&at| &self.products.as_ref()[at]);
        products.filter(|product| fits(entry, product)).collect()
    }

    /// The printings of one item a line fits, in order of their product ids, each with the
    /// item's name as written in the release.
    fn alternatives(&self, entry: &Entry, printings: &[&ProductRow]) -> Vec<Alternative> {
        let names = self.named(&entry.name, None);
        let mut alternatives: Vec<Alternative> = (printings.iter())
            .map(|product| Alternative {
                item_id: product.item_id.clone(),
                name: (names.get(product.item_id.as_str()).copied())
                    .unwrap_or(&entry.name)
                    .to_owned(),
                product_id: Some(product.product_id.clone()),
            })
            .collect();
        alternatives.sort_by(|a, b| a.product_id.cmp(&b.product_id));
        alternatives
    }

    /// The items a name means, in order of their ids, each with the name as written in the
    /// release. A qualifier on the line keeps only the items that carry it.
    fn named(&self, name: &str, qualifier: Option<&str>) -> BTreeMap<&str, &str> {
        let at = self.by_name.get(&fold(name)).map_or(&[][..], Vec::as_slice);
        let rows = at.iter().map(|&at| &self.names.as_ref()[at]);
        let fits = |row: &&NameRow| {
            qualifier.is_none_or(|wanted| row.qualifier.as_deref().map(fold) == Some(fold(wanted)))
        };
        rows.filter(fits)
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

/// Whether a product is the printing a line names. A line that names its edition names its
/// printing whole, so the art variation must match too, absent meaning the normal art; a line
/// with no edition is held only to an art variation it names.
fn fits(entry: &Entry, product: &ProductRow) -> bool {
    let same = |line: &Option<String>, printed: &Option<String>| {
        line.as_deref().map(fold) == printed.as_deref().map(fold)
    };
    let art = same(&entry.art_variation, &product.art_variation);
    match entry.edition {
        Some(_) => same(&entry.edition, &product.edition) && art,
        None => entry.art_variation.is_none() || art,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;

    fn line(edition: Option<&str>, art_variation: Option<&str>) -> Entry {
        Entry {
            edition: edition.map(str::to_owned),
            art_variation: art_variation.map(str::to_owned),
            ..text::entry(1, "1 Snatch", 1, "Snatch", "main")
        }
    }

    fn printing(edition: &str, art_variation: Option<&str>) -> ProductRow {
        ProductRow {
            product_id: format!("{edition}:{art_variation:?}"),
            item_id: "snatch-red".to_owned(),
            set_code: "WTR".to_owned(),
            collector_number: "WTR167".to_owned(),
            external_ids: Vec::new(),
            card_id: Some("WTR167".to_owned()),
            edition: Some(edition.to_owned()),
            art_variation: art_variation.map(str::to_owned),
            frame: None,
            border: None,
            promo: None,
            pitch: Some(1),
        }
    }

    #[test]
    fn a_line_that_names_its_edition_names_its_printing_whole() {
        let alpha = printing("alpha", None);
        let extended = printing("alpha", Some("extended_art"));
        assert!(fits(&line(Some("Alpha"), None), &alpha));
        assert!(!fits(&line(Some("alpha"), None), &extended));
        assert!(fits(&line(Some("alpha"), Some("extended_art")), &extended));
        assert!(!fits(&line(Some("unlimited"), None), &alpha));
    }

    #[test]
    fn a_line_with_no_edition_is_held_only_to_the_art_variation_it_names() {
        let alpha = printing("alpha", None);
        let extended = printing("unlimited", Some("extended_art"));
        assert!(fits(&line(None, None), &alpha) && fits(&line(None, None), &extended));
        assert!(fits(&line(None, Some("extended_art")), &extended));
        assert!(!fits(&line(None, Some("extended_art")), &alpha));
    }

    #[test]
    fn a_line_whose_edition_the_release_lacks_is_matched_to_the_card_of_its_set_and_number() {
        let products = [printing("first", None), printing("unlimited", None)];
        let names = [NameRow {
            item_id: "snatch-red".to_owned(),
            name: "Snatch".to_owned(),
            qualifier: None,
        }];
        let entry = Entry {
            set_code: Some("WTR".to_owned()),
            collector_number: Some("WTR167".to_owned()),
            ..line(Some("alpha"), None)
        };
        let list = ListText {
            stamp: Stamp::default(),
            game: "fab".to_owned(),
            title: None,
            entries: vec![entry],
            problems: Vec::new(),
        };
        let resolved = resolve(&list, &names, &products, None);
        let [matched] = resolved.entries.as_slice() else {
            panic!("one entry")
        };
        assert_eq!(matched.item_id.as_deref(), Some("snatch-red"));
        assert_eq!(matched.product_id, None);
        assert_eq!(matched.alternatives.len(), 2);
        let codes: Vec<&str> = resolved.problems.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, ["list.edition_unknown"]);
    }

    #[test]
    fn items_left_out_are_matched_to_no_more() {
        let name = |item: &str| NameRow {
            item_id: item.to_owned(),
            name: "Snatch".to_owned(),
            qualifier: None,
        };
        let names = [name("snatch-red"), name("snatch-blue")];
        let list = ListText {
            stamp: Stamp::default(),
            game: "fab".to_owned(),
            title: None,
            entries: vec![text::entry(1, "1 Snatch", 1, "Snatch", "main")],
            problems: Vec::new(),
        };
        let resolver = Resolver::new(&names[..], &[][..]);
        assert!(resolver.resolve(&list, None).entries[0].item_id.is_none());
        let left = resolver.leaving_out(&["snatch-blue".to_owned()]);
        let matched = &left.resolve(&list, None).entries[0];
        assert_eq!(matched.item_id.as_deref(), Some("snatch-red"));
    }
}
