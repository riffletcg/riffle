//! A game's rows made ready once to be searched many times.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use riffle_core_api::{Matches, NameRow, Ordered, ProductRow, Row, SearchDataset, Stamp};
use riffle_core_names::fold;

use crate::eval::Folds;
use crate::order::sorted;
use crate::parse::parse;
use crate::suggest::Names;

/// A game's rows with their text folded, and the item and own name of each row, built once
/// from a release's search dataset and then asked any number of searches.
///
/// A row's item is the item its product is a printing of, or the row itself when no product
/// names it. An item's own name is the first of its names, or its id when it has none. The
/// index keeps the whole dataset, so a host that built it from the tables reads the joined
/// rows back from it rather than sending them across again, and shares its names and
/// products with whatever else reads them, such as a list's resolver.
#[derive(Clone, Debug)]
pub struct SearchIndex {
    game: String,
    release: Option<String>,
    rows: Vec<Row>,
    /// The rows' text folded, in the rows' order.
    folds: Folds,
    names: Arc<[NameRow]>,
    products: Arc<[ProductRow]>,
    collectible: Vec<String>,
    /// The item of each product, by the product's id.
    items: HashMap<String, String>,
    /// Each item's own name, folded, by the item's id.
    own_names: HashMap<String, String>,
    /// The rows' names, for a search that matches nothing; made the first time one does, so
    /// that building the index costs no more.
    suggestions: OnceLock<Names>,
}

impl SearchIndex {
    /// Fold a game's rows of a release's search dataset, and learn each row's item and each
    /// item's own name from its names and products.
    pub fn new(game: &str, dataset: SearchDataset) -> Self {
        let mut own_names = HashMap::new();
        for name in &dataset.names {
            if !own_names.contains_key(&name.item_id) {
                own_names.insert(name.item_id.clone(), fold(&name.name));
            }
        }
        Self {
            game: game.to_owned(),
            items: (dataset.products.iter())
                .map(|product| (product.product_id.clone(), product.item_id.clone()))
                .collect(),
            own_names,
            release: dataset.stamp.release,
            folds: Folds::new(&dataset.rows),
            rows: dataset.rows,
            names: dataset.names.into(),
            products: dataset.products.into(),
            collectible: dataset.collectible,
            suggestions: OnceLock::new(),
        }
    }

    /// The dataset the index was built from, as `search_dataset` joined it.
    pub fn dataset(&self) -> SearchDataset {
        SearchDataset {
            stamp: Stamp::new(self.release.clone()),
            rows: self.rows.clone(),
            names: self.names.to_vec(),
            products: self.products.to_vec(),
            collectible: self.collectible.clone(),
        }
    }

    /// The game the rows are of.
    pub fn game(&self) -> &str {
        &self.game
    }

    /// The release the rows are of.
    pub fn release(&self) -> Option<&str> {
        self.release.as_deref()
    }

    /// Every name each item goes by, its own first, shared rather than copied.
    pub fn names(&self) -> &Arc<[NameRow]> {
        &self.names
    }

    /// The products a set and number are matched by, shared rather than copied.
    pub fn products(&self) -> &Arc<[ProductRow]> {
        &self.products
    }

    /// The ids of the items a list can be built from.
    pub fn collectible(&self) -> &[String] {
        &self.collectible
    }

    /// The rows a search matches, in the order given, with the name it asks for, or the
    /// errors in the search text. A search for a name that matches nothing is offered the
    /// nearest name, as [`SearchIndex::closest_name`] finds it.
    pub fn search(&self, text: &str) -> Matches {
        let (ids, asked, errors) = match parse(&self.game, text) {
            Ok(query) => {
                let matched = (self.rows.iter().enumerate())
                    .filter(|(at, row)| query.matches_with(row, self.folds.row(*at)));
                let ids: Vec<String> = matched.map(|(_, row)| row.id.clone()).collect();
                (ids, query.asked_name(), Vec::new())
            }
            Err(errors) => (Vec::new(), None, errors),
        };
        let suggestion = (asked.as_deref())
            .filter(|_| ids.is_empty())
            .and_then(|asked| self.closest_name(asked));
        Matches {
            stamp: Stamp::new(self.release.clone()),
            ids,
            asked,
            suggestion,
            errors,
        }
    }

    /// The rows' name nearest a name asked for, folded, as the release writes it; none when
    /// no name is near enough or the name is one of them. `suggest` gives the rule.
    pub fn closest_name(&self, asked: &str) -> Option<String> {
        let names = self.suggestions.get_or_init(|| Names::new(&self.rows));
        names.closest(asked)
    }

    /// The items of the rows named, each once, in the order a search's answer shows them,
    /// given the name the search asks for, folded, as [`SearchIndex::search`] gives it.
    pub fn order(&self, asked: Option<&str>, ids: &[String]) -> Ordered {
        let mut seen = HashSet::new();
        let items = (ids.iter())
            .map(|id| self.items.get(id).unwrap_or(id).as_str())
            .filter(|item| seen.insert(*item))
            .map(|item| {
                let name = self.own_names.get(item).map(String::as_str);
                (name.map_or_else(|| fold(item).into(), Cow::Borrowed), item)
            });
        Ordered {
            stamp: Stamp::new(self.release.clone()),
            ids: sorted(asked, items),
        }
    }
}
