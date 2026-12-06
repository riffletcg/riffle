//! The browser's view of the exported functions.
//!
//! `wasm-bindgen` passes records as JavaScript objects, typed by the TypeScript definitions
//! the data's own annotations generate. Reading such an object can fail, so each function
//! here takes the object as it is and converts it inside, where a failure is an ordinary
//! error that JavaScript can catch.

use riffle_core_api::{
    Answer, Applied, AppliedAll, BuiltIndex, Calibration, CardGroup, Castability, Chance, Check,
    Cost, DeviceKeys, Distribution, EntityDigest, GameLog, IndexEntry, IndexInfo, IndexSpec,
    KdfParams, Keyring, ListText, Look, Matches, Mulligans, NameRow, NewAccount, NewSpaceKey, Odds,
    Opened, Operation, Outgoing, PassphraseWrap, PhotoReading, PlayedTable, Probe, ProductRow,
    Progress, Proportion, Pulled, QueryError, ResolvedList, Round, Row, Rows, Scan, ScanSettings,
    Sealed, SearchDataset, Shape, ShapeCard, Signals, Source, SpaceKey, StackCount, Standings,
    Swaps, TableRow, Verification, Zone,
};
use tsify::Ts;
use wasm_bindgen::JsError;
use wasm_bindgen::prelude::wasm_bindgen;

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

/// Records, alone and in lists, which cross as typed objects.
macro_rules! records {
    ( $( $ty:ty ),* ) => { $(
        impl Crossing for $ty {
            type Js = Ts<$ty>;
            fn take(js: Self::Js) -> Result<Self, JsError> {
                Ok(js.to_rust()?)
            }
            fn give(self) -> Result<Self::Js, JsError> {
                Ok(tsify::Tsify::into_ts(&self)?)
            }
        }

        impl Crossing for Vec<$ty> {
            type Js = Vec<Ts<$ty>>;
            fn take(js: Self::Js) -> Result<Self, JsError> {
                js.into_iter().map(Crossing::take).collect()
            }
            fn give(self) -> Result<Self::Js, JsError> {
                self.into_iter().map(Crossing::give).collect()
            }
        }
    )* };
}

plain!(
    String,
    u32,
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
records!(
    Answer,
    Applied,
    AppliedAll,
    BuiltIndex,
    Calibration,
    CardGroup,
    Castability,
    Chance,
    Check,
    Cost,
    DeviceKeys,
    Distribution,
    EntityDigest,
    GameLog,
    IndexEntry,
    IndexInfo,
    IndexSpec,
    KdfParams,
    Keyring,
    ListText,
    Look,
    Matches,
    Mulligans,
    NameRow,
    NewAccount,
    NewSpaceKey,
    Odds,
    Opened,
    Operation,
    Outgoing,
    PassphraseWrap,
    PhotoReading,
    PlayedTable,
    Probe,
    ProductRow,
    Progress,
    Proportion,
    Pulled,
    QueryError,
    ResolvedList,
    Round,
    Row,
    Rows,
    Scan,
    ScanSettings,
    SearchDataset,
    Sealed,
    Shape,
    ShapeCard,
    Signals,
    Source,
    SpaceKey,
    StackCount,
    Standings,
    Swaps,
    TableRow,
    Verification,
    Zone
);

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
