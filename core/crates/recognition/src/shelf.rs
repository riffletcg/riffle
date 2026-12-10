//! The indexes a host has loaded, each under a name the host chose, usually the game's.
//!
//! A scan runs many times a second, so an index is loaded once and then named. An index is
//! kept in memory, whether it was given as bytes or read from a file. A file is read whole
//! rather than mapped: every scan reads every fingerprint, so a mapping would bring the
//! whole file into memory all the same, and a mapped file cut short underneath would crash
//! the host where a read file is only refused.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

use riffle_core_api::{
    Code, IndexInfo, Outcome, Problem, Scan, ScanSettings, Signals, Stamp, text_to_bytes,
};

use crate::index::{Index, Layout};
use crate::{decide, describe};

struct Loaded {
    bytes: Vec<u8>,
    layout: Layout,
}

static SHELF: RwLock<BTreeMap<String, Arc<Loaded>>> = RwLock::new(BTreeMap::new());

/// Load an index from its bytes and keep it under a name, in place of any index there.
pub fn load(name: &str, bytes: Vec<u8>) -> IndexInfo {
    let layout = match Layout::read(&bytes) {
        Ok(layout) => layout,
        Err(problem) => return describe(Err(problem)),
    };
    let loaded = Arc::new(Loaded { bytes, layout });
    let info = describe(Ok(Index::new(&loaded.bytes, &loaded.layout)));
    let mut shelf = SHELF.write().unwrap_or_else(PoisonError::into_inner);
    shelf.insert(name.to_owned(), loaded);
    info
}

/// Load an index from a file and keep it under a name, as [`load`] keeps its bytes.
pub fn open(name: &str, path: &str) -> IndexInfo {
    match std::fs::read(path) {
        Ok(bytes) => load(name, bytes),
        Err(_) => {
            let params = [("what", "file".into())];
            describe(Err(Problem::new(
                Code::RecognitionIndexInvalid,
                "",
                &params,
            )))
        }
    }
}

/// Forget the index kept under a name, and say whether there was one.
pub fn unload(name: &str) -> bool {
    let mut shelf = SHELF.write().unwrap_or_else(PoisonError::into_inner);
    shelf.remove(name).is_some()
}

/// Decide what a card is against the index kept under a name. The fingerprint is text, as
/// bytes cross.
pub fn recognize(
    name: &str,
    fingerprint: &str,
    signals: &Signals,
    settings: &ScanSettings,
) -> Scan {
    let decided = with_index(name, |index| match text_to_bytes(fingerprint) {
        Some(fingerprint) => decide(index, &fingerprint, signals, settings),
        None => {
            let params = [("size", 0_u32.into()), ("expected", index.width().into())];
            refused(Code::RecognitionFingerprintSize, &params)
        }
    });
    decided.unwrap_or_else(refused_by)
}

/// Read the index kept under a name, or say that none is.
pub(crate) fn with_index<T>(name: &str, read: impl FnOnce(&Index) -> T) -> Result<T, Problem> {
    let loaded = {
        let shelf = SHELF.read().unwrap_or_else(PoisonError::into_inner);
        shelf.get(name).cloned()
    };
    match loaded {
        Some(loaded) => Ok(read(&Index::new(&loaded.bytes, &loaded.layout))),
        None => Err(Problem::new(
            Code::RecognitionIndexMissing,
            "",
            &[("name", name.into())],
        )),
    }
}

fn refused(code: Code, params: &[(&str, riffle_core_api::Value)]) -> Scan {
    refused_by(Problem::new(code, "", params))
}

fn refused_by(problem: Problem) -> Scan {
    Scan {
        stamp: Stamp::new(None),
        outcome: Outcome::Refuse,
        reason: None,
        product_id: None,
        finish: None,
        score: 0.0,
        margin: 0.0,
        threshold: 0.0,
        required_margin: 0.0,
        model_version: None,
        candidates: Vec::new(),
        problems: vec![problem],
    }
}
