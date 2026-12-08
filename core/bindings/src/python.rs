//! The Python module: the exported functions, the classes of the data that crosses, the
//! search index, and resampled matchups.
//!
//! The module is declared, not built at import, so that its type stubs can be read out of
//! the compiled library.

use riffle_core_api::{
    Collection, ExpectedWinRate, FieldShare, Imported, ListText, Matches, Matchup, Moment, NameRow,
    Ordered, ProductPrinting, ProductRow, ResolvedList, Row, SearchDataset, TableRow,
};

/// Defines the module from the exported functions and the types of `riffle-core-api`.
macro_rules! module {
    ( functions [ $( $function:ident, )* ] classes [ $( $class:ident, )* ] ) => {
        #[pyo3::pymodule(name = "riffle_core")]
        mod python_module {
            #[pymodule_export]
            use super::{ $( $function ),* };
            #[pymodule_export]
            use riffle_core_api::{ $( $class ),* };
            #[pymodule_export]
            use super::{ResampledMatchups, SearchIndex};
        }
    };
}

pub(crate) use module;

/// The search index as a Python class.
#[pyo3::pymethods]
impl crate::SearchIndex {
    /// Build the index of a game's rows of a release, with the names and products that say
    /// each row's item and each item's own name.
    #[new]
    fn build(
        game: String,
        release: Option<String>,
        rows: Vec<Row>,
        names: Vec<NameRow>,
        products: Vec<ProductRow>,
    ) -> Self {
        Self::new(game, release, rows, names, products)
    }

    /// Join a game's rows of the three tables of a release's search dataset, as
    /// `search_dataset` does, and build the index of them.
    #[staticmethod]
    #[pyo3(name = "from_tables")]
    fn joined(
        game: String,
        release: Option<String>,
        items: Vec<TableRow>,
        printings: Vec<TableRow>,
        names: Vec<TableRow>,
    ) -> Self {
        Self::from_tables(game, release, items, printings, names)
    }

    /// Build the index of a game's printings, as a printings file gives them, from the rows
    /// of the three search tables they make.
    #[staticmethod]
    #[pyo3(name = "from_printings")]
    fn printed(game: String, release: Option<String>, printings: Vec<ProductPrinting>) -> Self {
        Self::from_printings(game, release, printings)
    }

    /// The joined dataset the index was built from: what `search_dataset` gives for the
    /// same tables.
    #[pyo3(name = "dataset")]
    fn joined_dataset(&self) -> SearchDataset {
        self.dataset()
    }

    /// The rows a search matches, in the order given.
    #[pyo3(name = "search")]
    fn find(&self, text: String) -> Matches {
        self.search(text)
    }

    /// The items of the rows named, each once, in the order a search's answer shows them,
    /// given the name the search asks for, folded, as `search` gives it.
    #[pyo3(name = "order_items")]
    fn ordered(&self, asked: Option<String>, ids: Vec<String>) -> Ordered {
        self.order_items(asked, ids)
    }

    /// Match a list's entries against the names and products the index keeps: what
    /// `resolve_list` gives for the same list, names, products, and release.
    #[pyo3(name = "resolve_list")]
    fn resolved(&self, list: ListText) -> ResolvedList {
        self.resolve_list(list)
    }

    /// Match a collection's rows of the index's game against the names and products the
    /// index keeps: what `match_collection` gives for the same collection, game, names,
    /// products, and release.
    #[pyo3(name = "match_collection")]
    fn matched(&self, collection: Collection) -> ResolvedList {
        self.match_collection(collection)
    }

    /// Import a collection file of the index's game into the local database at a path, at a
    /// moment, matched against the names and products the index keeps: what
    /// `import_collection` does with the same file, currency, game, names, products, and
    /// release.
    #[pyo3(name = "import_collection")]
    fn imported(
        &self,
        database: String,
        text: String,
        file_name: Option<String>,
        currency: Option<String>,
        at: Moment,
    ) -> Imported {
        self.import_collection(database, text, file_name, currency, at)
    }

    /// What importing a collection file of the index's game would do, with nothing kept:
    /// what `preview_import` gives for the same file, currency, game, names, products, and
    /// release.
    #[pyo3(name = "preview_import")]
    fn previewed(&self, database: String, text: String, currency: Option<String>) -> Imported {
        self.preview_import(database, text, currency)
    }

    /// Match an import's rows that matched no card, or more than one, again against the
    /// names and products the index keeps: what `rerun_import` does with the same import,
    /// names, products, and release.
    #[pyo3(name = "rerun_import")]
    fn rerun(
        &self,
        database: String,
        import_id: String,
        left_out: Vec<String>,
        at: Moment,
    ) -> Imported {
        self.rerun_import(database, import_id, left_out, at)
    }

    /// Settle one row of an import that fit several cards to the one the person chose: its
    /// item, and the product of the printing chosen, which the index finds among those it
    /// keeps. What `settle_import_row` does with the same row, item, product, and release.
    #[pyo3(name = "settle_import_row")]
    fn settled(
        &self,
        database: String,
        import_id: String,
        row: u32,
        item_id: String,
        product_id: Option<String>,
        at: Moment,
    ) -> Imported {
        self.settle_import_row(database, import_id, row, item_id, product_id, at)
    }
}

/// Resampled matchups as a Python class.
#[pyo3::pymethods]
impl crate::ResampledMatchups {
    /// Resample an archetype's decided matches against each opponent.
    #[new]
    fn build(archetype: String, matchups: Vec<Matchup>) -> Self {
        Self::new(archetype, matchups)
    }

    /// The match win rate the archetype can expect against a field, with a 95 % percentile
    /// bootstrap interval: what `expected_win_rate` gives for the same matches and field.
    #[pyo3(name = "expected_win_rate")]
    fn weigh(&self, field: Vec<FieldShare>) -> ExpectedWinRate {
        self.expected_win_rate(field)
    }
}
