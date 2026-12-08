//! The browser's view of the exported functions.
//!
//! `wasm-bindgen` passes records as JavaScript objects, typed by the TypeScript definitions
//! the data's own annotations generate. Reading such an object can fail, so each function
//! here takes the object as it is and converts it inside, where a failure is an ordinary
//! error that JavaScript can catch. The search index and resampled matchups are classes, with
//! the same conversions.

use riffle_core_api::{
    Collection, ExpectedWinRate, FieldShare, Imported, ListText, Matches, Matchup, Moment, NameRow,
    Ordered, ProductPrinting, ProductRow, Progress, ResolvedList, Row, SearchDataset, TableRow,
};
use tsify::Ts;
use wasm_bindgen::JsError;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::{ResampledMatchups, SearchIndex};

/// How a type crosses to and from JavaScript.
pub(crate) trait Crossing: Sized {
    type Js;
    fn take(js: Self::Js) -> Result<Self, JsError>;
    fn give(self) -> Result<Self::Js, JsError>;
}

/// Types `wasm-bindgen` carries itself.
macro_rules! plain {
    ( $( $ty:ty ),* ) => { $(
        impl Crossing for $ty {
            type Js = $ty;
            fn take(js: Self::Js) -> Result<Self, JsError> {
                Ok(js)
            }
            fn give(self) -> Result<Self::Js, JsError> {
                Ok(self)
            }
        }
    )* };
}

/// Records, alone, in lists, and where they may be absent, which cross as typed objects. The
/// list of records is the one in `lib.rs`, which a test holds to the types of
/// `riffle-core-api`.
macro_rules! records {
    ( $( $ty:ident ),* ) => { $(
        impl crate::wasm::Crossing for $ty {
            type Js = tsify::Ts<$ty>;
            fn take(js: Self::Js) -> Result<Self, wasm_bindgen::JsError> {
                Ok(js.to_rust()?)
            }
            fn give(self) -> Result<Self::Js, wasm_bindgen::JsError> {
                Ok(tsify::Tsify::into_ts(&self)?)
            }
        }

        impl crate::wasm::Crossing for Vec<$ty> {
            type Js = Vec<tsify::Ts<$ty>>;
            fn take(js: Self::Js) -> Result<Self, wasm_bindgen::JsError> {
                js.into_iter().map(crate::wasm::Crossing::take).collect()
            }
            fn give(self) -> Result<Self::Js, wasm_bindgen::JsError> {
                self.into_iter().map(crate::wasm::Crossing::give).collect()
            }
        }

        impl crate::wasm::Crossing for Option<$ty> {
            type Js = Option<tsify::Ts<$ty>>;
            fn take(js: Self::Js) -> Result<Self, wasm_bindgen::JsError> {
                js.map(crate::wasm::Crossing::take).transpose()
            }
            fn give(self) -> Result<Self::Js, wasm_bindgen::JsError> {
                self.map(crate::wasm::Crossing::give).transpose()
            }
        }
    )* };
}

pub(crate) use records;

plain!(
    String,
    u32,
    i32,
    f64,
    bool,
    Option<String>,
    Vec<u8>,
    Vec<String>,
    Vec<f64>
);

/// A count of 64 bits crosses as a JavaScript number, as it does inside a record, so it is
/// exact up to 2^53 and an argument past that, or not a whole number, is refused.
impl Crossing for u64 {
    type Js = f64;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the number is cast only once it is a whole number from nought to 2^53"
    )]
    fn take(js: Self::Js) -> Result<Self, JsError> {
        const EXACT: f64 = 9_007_199_254_740_992.0;
        if js.fract() == 0.0 && (0.0..=EXACT).contains(&js) {
            Ok(js as u64)
        } else {
            Err(JsError::new(&format!("{js} is not a count")))
        }
    }
    fn give(self) -> Result<Self::Js, JsError> {
        Ok(self as f64)
    }
}

/// Defines the JavaScript function for each exported function.
macro_rules! functions {
    ( $( $(#[$meta:meta])* fn $name:ident( $( $arg:ident : $ty:ty ),* ) -> $ret:ty; )* ) => {
        mod js {
            use wasm_bindgen::prelude::wasm_bindgen;

            use super::wasm::Crossing;
            #[allow(unused_imports)]
            use super::*;

            $(
                $(#[$meta])*
                #[wasm_bindgen]
                pub fn $name(
                    $( $arg: <$ty as Crossing>::Js ),*
                ) -> Result<<$ret as Crossing>::Js, wasm_bindgen::JsError> {
                    Crossing::give(super::$name( $( Crossing::take($arg)? ),* ))
                }
            )*
        }
    };
}

pub(crate) use functions;

/// Keep the local database in the browser's own storage, where it outlasts the page,
/// before any other sync function is called. It needs a dedicated worker in a secure
/// context; anywhere else the result holds a problem and the database stays in memory.
///
/// The browser lends its storage only after a wait, so this is the one function that
/// returns a promise, and the one that only the browser has.
#[wasm_bindgen]
pub async fn sync_keep_in_browser() -> Result<Ts<Progress>, JsError> {
    riffle_core_sync::keep_in_browser().await.give()
}

/// The search index as a JavaScript class. Its memory is the module's, which JavaScript's
/// collector does not see, so a page calls `free()` when it is done with the index.
#[wasm_bindgen]
impl SearchIndex {
    /// Build the index of a game's rows of a release, with the names and products that say
    /// each row's item and each item's own name.
    #[wasm_bindgen(constructor)]
    pub fn build(
        game: String,
        release: Option<String>,
        rows: Vec<Ts<Row>>,
        names: Vec<Ts<NameRow>>,
        products: Vec<Ts<ProductRow>>,
    ) -> Result<Self, JsError> {
        let (rows, names, products) = (
            Crossing::take(rows)?,
            Crossing::take(names)?,
            Crossing::take(products)?,
        );
        Ok(Self::new(game, release, rows, names, products))
    }

    /// Join a game's rows of the three tables of a release's search dataset, as
    /// `search_dataset` does, and build the index of them.
    #[wasm_bindgen(js_name = from_tables)]
    pub fn joined(
        game: String,
        release: Option<String>,
        items: Vec<Ts<TableRow>>,
        printings: Vec<Ts<TableRow>>,
        names: Vec<Ts<TableRow>>,
    ) -> Result<Self, JsError> {
        let (items, printings, names) = (
            Crossing::take(items)?,
            Crossing::take(printings)?,
            Crossing::take(names)?,
        );
        Ok(Self::from_tables(game, release, items, printings, names))
    }

    /// Build the index of a game's printings, as a printings file gives them, from the rows
    /// of the three search tables they make.
    #[wasm_bindgen(js_name = from_printings)]
    pub fn printed(
        game: String,
        release: Option<String>,
        printings: Vec<Ts<ProductPrinting>>,
    ) -> Result<Self, JsError> {
        Ok(Self::from_printings(
            game,
            release,
            Crossing::take(printings)?,
        ))
    }

    /// The joined dataset the index was built from: what `search_dataset` gives for the
    /// same tables.
    #[wasm_bindgen(js_name = dataset)]
    pub fn joined_dataset(&self) -> Result<Ts<SearchDataset>, JsError> {
        self.dataset().give()
    }

    /// The rows a search matches, in the order given.
    #[wasm_bindgen(js_name = search)]
    pub fn find(&self, text: String) -> Result<Ts<Matches>, JsError> {
        self.search(text).give()
    }

    /// The items of the rows named, each once, in the order a search's answer shows them,
    /// given the name the search asks for, folded, as `search` gives it.
    #[wasm_bindgen(js_name = order_items)]
    pub fn ordered(&self, asked: Option<String>, ids: Vec<String>) -> Result<Ts<Ordered>, JsError> {
        self.order_items(asked, ids).give()
    }

    /// Match a list's entries against the names and products the index keeps: what
    /// `resolve_list` gives for the same list, names, products, and release.
    #[wasm_bindgen(js_name = resolve_list)]
    pub fn resolved(&self, list: Ts<ListText>) -> Result<Ts<ResolvedList>, JsError> {
        self.resolve_list(Crossing::take(list)?).give()
    }

    /// Match a collection's rows of the index's game against the names and products the
    /// index keeps: what `match_collection` gives for the same collection, game, names,
    /// products, and release.
    #[wasm_bindgen(js_name = match_collection)]
    pub fn matched(&self, collection: Ts<Collection>) -> Result<Ts<ResolvedList>, JsError> {
        self.match_collection(Crossing::take(collection)?).give()
    }

    /// Import a collection file of the index's game into the local database at a path, at a
    /// moment, matched against the names and products the index keeps: what
    /// `import_collection` does with the same file, currency, game, names, products, and
    /// release.
    #[wasm_bindgen(js_name = import_collection)]
    pub fn imported(
        &self,
        database: String,
        text: String,
        file_name: Option<String>,
        currency: Option<String>,
        at: Ts<Moment>,
    ) -> Result<Ts<Imported>, JsError> {
        let at = Crossing::take(at)?;
        self.import_collection(database, text, file_name, currency, at)
            .give()
    }

    /// What importing a collection file of the index's game would do, with nothing kept:
    /// what `preview_import` gives for the same file, currency, game, names, products, and
    /// release.
    #[wasm_bindgen(js_name = preview_import)]
    pub fn previewed(
        &self,
        database: String,
        text: String,
        currency: Option<String>,
    ) -> Result<Ts<Imported>, JsError> {
        self.preview_import(database, text, currency).give()
    }

    /// Match an import's rows that matched no card, or more than one, again against the
    /// names and products the index keeps: what `rerun_import` does with the same import,
    /// names, products, and release.
    #[wasm_bindgen(js_name = rerun_import)]
    pub fn rerun(
        &self,
        database: String,
        import_id: String,
        left_out: Vec<String>,
        at: Ts<Moment>,
    ) -> Result<Ts<Imported>, JsError> {
        self.rerun_import(database, import_id, left_out, Crossing::take(at)?)
            .give()
    }

    /// Settle one row of an import that fit several cards to the one the person chose: its
    /// item, and the product of the printing chosen, which the index finds among those it
    /// keeps. What `settle_import_row` does with the same row, item, product, and release.
    #[wasm_bindgen(js_name = settle_import_row)]
    pub fn settled(
        &self,
        database: String,
        import_id: String,
        row: u32,
        item_id: String,
        product_id: Option<String>,
        at: Ts<Moment>,
    ) -> Result<Ts<Imported>, JsError> {
        let at = Crossing::take(at)?;
        self.settle_import_row(database, import_id, row, item_id, product_id, at)
            .give()
    }
}

/// Resampled matchups as a JavaScript class. Its memory is the module's, which JavaScript's
/// collector does not see, so a page calls `free()` when it is done with them.
#[wasm_bindgen]
impl ResampledMatchups {
    /// Resample an archetype's decided matches against each opponent.
    #[wasm_bindgen(constructor)]
    pub fn build(archetype: String, matchups: Vec<Ts<Matchup>>) -> Result<Self, JsError> {
        Ok(Self::new(archetype, Crossing::take(matchups)?))
    }

    /// The match win rate the archetype can expect against a field, with a 95 % percentile
    /// bootstrap interval: what `expected_win_rate` gives for the same matches and field.
    #[wasm_bindgen(js_name = expected_win_rate)]
    pub fn weigh(&self, field: Vec<Ts<FieldShare>>) -> Result<Ts<ExpectedWinRate>, JsError> {
        self.expected_win_rate(Crossing::take(field)?).give()
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn error(message: String);
}

/// Write a panic's message to the console as the module stops, where the error JavaScript
/// catches says only that the module reached unreachable code. Runs once, when the module
/// is started.
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|panic| error(panic.to_string())));
}
