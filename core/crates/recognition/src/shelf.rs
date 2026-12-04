//! The indexes a host has loaded, each under a name the host chose, usually the game's.
//!
//! A scan runs many times a second, so an index is loaded once and then named. An index
//! given as bytes is kept in memory; an index given as a path is mapped, so its pages are
//! read from the file as the search touches them and nothing is copied.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

use riffle_core_api::{
    Code, IndexInfo, Outcome, Problem, Scan, ScanSettings, Signals, Stamp, text_to_bytes,
};

use crate::index::{Index, Layout};
use crate::{decide, describe};

/// The bytes of an index, wherever they are.
enum Bytes {
    Held(Vec<u8>),
    #[cfg(not(target_family = "wasm"))]
    Mapped(memmap2::Mmap),
}

impl Bytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Held(bytes) => bytes,
            #[cfg(not(target_family = "wasm"))]
            Self::Mapped(map) => map,
        }
    }
}

struct Loaded {
    bytes: Bytes,
    layout: Layout,
}

static SHELF: RwLock<BTreeMap<String, Arc<Loaded>>> = RwLock::new(BTreeMap::new());

fn shelve(name: &str, bytes: Bytes) -> IndexInfo {
    let layout = match Layout::read(bytes.as_slice()) {
        Ok(layout) => layout,
        Err(problem) => return describe(Err(problem)),
    };
    let loaded = Arc::new(Loaded { bytes, layout });
    let info = describe(Ok(Index::new(loaded.bytes.as_slice(), &loaded.layout)));
    let mut shelf = SHELF.write().unwrap_or_else(PoisonError::into_inner);
    shelf.insert(name.to_owned(), loaded);
    info
}

/// Load an index from its bytes and keep it under a name, in place of any index there.
pub fn load(name: &str, bytes: Vec<u8>) -> IndexInfo {
    shelve(name, Bytes::Held(bytes))
}

/// Load an index from a file and keep it under a name. The file is mapped, not read, and
/// must not change while it is loaded.
pub fn open(name: &str, path: &str) -> IndexInfo {
    let unreadable = |_| {
        let params = [("what", "file".into())];
        describe(Err(Problem::new(
            Code::RecognitionIndexInvalid,
            "",
            &params,
        )))
    };
    #[cfg(not(target_family = "wasm"))]
    let bytes = std::fs::File::open(path).and_then(|file| {
        // SAFETY: the mapping is read-only, and the host keeps the file unchanged while the
        // index is loaded, as this function's contract says.
        unsafe { memmap2::Mmap::map(&file) }.map(Bytes::Mapped)
    });
    #[cfg(target_family = "wasm")]
    let bytes = std::fs::read(path).map(Bytes::Held);
    match bytes {
        Ok(bytes) => shelve(name, bytes),
        Err(error) => unreadable(error),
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
        Some(loaded) => Ok(read(&Index::new(loaded.bytes.as_slice(), &loaded.layout))),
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
