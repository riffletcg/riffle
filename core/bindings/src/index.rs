//! The first object that crosses: a search index, which a host builds once from a release's
//! rows and asks many searches, lists, and collection files, so the rows cross once and each
//! answer is small.

use std::sync::Arc;

use riffle_core_api::{
    Collection, Imported, ListText, Matches, Moment, NameRow, Ordered, ProductPrinting, ProductRow,
    ResolvedList, Row, SearchDataset, Stamp, TableRow,
};
use riffle_core_lists as lists;
use riffle_core_query as query;
use riffle_core_scan as scan;

/// A game's rows of a release, made ready once to be searched many times.
///
/// A host builds it from the release's three search tables with `from_tables`, which joins
/// them as `search_dataset` does and keeps the joined dataset, which `dataset` gives back:
/// the rows cross into the core once, as tables, and out once, joined. A host that already
/// holds joined rows builds it from them with the constructor. Building folds the rows' text,
/// which is most of a search's work; each search and each ordering then reads the folded
/// rows. Building also makes the names and products ready to match lists and collection
/// files against, so that a list or a file crosses in alone. The index holds no storage: an
/// import writes to the database at the path it is given, as `import_collection` does. It is
/// let go of when the host is done with the release: it is freed when Python, Swift, or
/// Kotlin drops it, and in the browser when the page calls its `free()`.
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
#[cfg_attr(feature = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
#[cfg_attr(feature = "python", pyo3::pyclass(frozen, module = "riffle_core"))]
pub struct SearchIndex {
    search: query::SearchIndex,
    lists: lists::Resolver<Arc<[NameRow]>, Arc<[ProductRow]>>,
}

#[cfg_attr(feature = "uniffi", uniffi::export)]
impl SearchIndex {
    /// Build the index of a game's joined rows of a release, with the names and products
    /// that say each row's item and each item's own name, and that a list is matched against.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(
        game: String,
        release: Option<String>,
        rows: Vec<Row>,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
    ) -> Self {
        let dataset = SearchDataset {
            stamp: Stamp::new(release),
            rows,
            names,
            products,
            collectible: Vec::new(),
        };
        let search = query::SearchIndex::new(&game, dataset);
        let lists = lists::Resolver::new(search.names().clone(), search.products().clone());
        Self { search, lists }
    }

    /// Join a game's rows of the three tables of a release's search dataset, as
    /// `search_dataset` does, and build the index of them. A list is matched against the
    /// names and products of the items the dataset names collectible, as a host gives them
    /// to `resolve_list`.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn from_tables(
        game: String,
        release: Option<String>,
        items: Vec<TableRow>,
        printings: Vec<TableRow>,
        names: Vec<TableRow>,
    ) -> Self {
        let dataset = query::search_dataset(&game, release, &items, &printings, &names);
        let search = query::SearchIndex::new(&game, dataset);
        let (names, products) = (search.names().clone(), search.products().clone());
        let lists = lists::Resolver::of_items(names, products, search.collectible());
        Self { search, lists }
    }

    /// Build the index of a game's printings, as a printings file gives them, from the rows
    /// of the three search tables they make: an item for each item they name, each one a
    /// card a list can be built from, a printing for each, and the names that tell a pitch.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn from_printings(
        game: String,
        release: Option<String>,
        printings: Vec<ProductPrinting>,
    ) -> Self {
        let (items, printings, names) = scan::search_tables(&game, &printings);
        Self::from_tables(game, release, items, printings, names)
    }

    /// The joined dataset the index was built from: what `search_dataset` gives for the
    /// same tables.
    pub fn dataset(&self) -> SearchDataset {
        self.search.dataset()
    }

    /// The rows a search matches, in the order given.
    pub fn search(&self, text: String) -> Matches {
        self.search.search(&text)
    }

    /// The items of the rows named, each once, in the order a search's answer shows them,
    /// given the name the search asks for, folded, as `search` gives it.
    pub fn order_items(&self, asked: Option<String>, ids: Vec<String>) -> Ordered {
        self.search.order(asked.as_deref(), &ids)
    }

    /// Match a list's entries against the names and products the index keeps: what
    /// `resolve_list` gives for the same list, names, products, and release.
    pub fn resolve_list(&self, list: ListText) -> ResolvedList {
        self.lists.resolve(&list, self.release())
    }

    /// Match a collection's rows of the index's game against the names and products the
    /// index keeps: what `match_collection` gives for the same collection, game, names,
    /// products, and release.
    pub fn match_collection(&self, collection: Collection) -> ResolvedList {
        let game = self.search.game();
        scan::match_collection(&collection, game, &self.lists, self.release())
    }

    /// Import a collection file of the index's game into the local database at a path, at a
    /// moment, matched against the names and products the index keeps: what
    /// `import_collection` does with the same file, currency, game, names, products, and
    /// release.
    pub fn import_collection(
        &self,
        database: String,
        text: String,
        file_name: Option<String>,
        currency: Option<String>,
        at: Moment,
    ) -> Imported {
        let (game, release) = (self.search.game(), self.release());
        let (currency, lists) = (currency.as_deref(), &self.lists);
        scan::import_collection(
            &database, game, &text, file_name, currency, lists, release, &at,
        )
    }

    /// What importing a collection file of the index's game into the local database at a
    /// path would do, matched against the names and products the index keeps, with nothing
    /// kept: what `preview_import` gives for the same file, currency, game, names, products,
    /// and release.
    pub fn preview_import(
        &self,
        database: String,
        text: String,
        currency: Option<String>,
    ) -> Imported {
        let (game, release) = (self.search.game(), self.release());
        let currency = currency.as_deref();
        scan::preview_import(&database, game, &text, currency, &self.lists, release)
    }

    /// Match an import's rows that matched no card, or more than one, again against the
    /// names and products the index keeps, those of the items left out aside: what
    /// `rerun_import` does with the same import, names, products, and release.
    pub fn rerun_import(
        &self,
        database: String,
        import_id: String,
        left_out: Vec<String>,
        at: Moment,
    ) -> Imported {
        let release = self.release();
        if left_out.is_empty() {
            scan::rerun_import(&database, &import_id, &self.lists, release, &at)
        } else {
            let lists = self.lists.leaving_out(&left_out);
            scan::rerun_import(&database, &import_id, &lists, release, &at)
        }
    }

    /// Settle one row of an import to the card the person chose: its item, and the product
    /// of the printing chosen, which the index finds among those it keeps. What `settle_import_row` does with the same row, item, and product.
    pub fn settle_import_row(
        &self,
        database: String,
        import_id: String,
        row: u32,
        item_id: String,
        product_id: Option<String>,
        at: Moment,
    ) -> Imported {
        let (products, product_id) = (self.search.products(), product_id.as_deref());
        scan::settle_import_row(
            &database, &import_id, row, &item_id, product_id, products, &at,
        )
    }
}

impl SearchIndex {
    /// The release the index's rows are of, which every answer is stamped with.
    fn release(&self) -> Option<String> {
        self.search.release().map(str::to_owned)
    }
}
