//! The Python module: the exported functions and the classes of the data that crosses.
//!
//! The module is declared, not built at import, so that its type stubs can be read out of
//! the compiled library.

/// Defines the module from the list of exported functions.
macro_rules! module {
    ( $( $name:ident ),* ) => {
        #[pyo3::pymodule(name = "riffle_core")]
        mod python_module {
            #[pymodule_export]
            use super::{ $( $name ),* };
            #[pymodule_export]
            use riffle_core_api::{
                AcceptedChange, AccountKeys, Alternative, Answer, AnswerKind, Applied, AppliedAll, BuiltIndex, Calibration,
                Candidate, CardCount, CardGroup, Castability, Chance, Change, Check, Choice, Cost,
                Counter, DeviceKeys, Distribution, EntityDigest, Entry, Exact, GameLog, How,
                IndexEntry, IndexInfo, IndexSpec, KdfParams, Kept, Keyring, ListText, LoggedDeck,
                LoggedDraft, LoggedGame, LoggedInventory, LoggedMatch, LoggedPick, Look, Matches,
                Mulligans, NameRow, NewAccount, NewSpaceKey, Notice, Odds, Opened, Operation,
                Outcome, Outgoing, Pairing, PassphraseWrap, PhotoReading, PlayedTable, Probe, Problem, ProductRow, Progress, Proportion, PullKind,
                Pulled, QueryError, RankReading, Record, ResolvedEntry, ResolvedList, Round, Row, Rows,
                Scan, ScanMode, ScanReason, ScanSettings, SearchDataset, Sealed, Severity, Shape, ShapeCard, Signals, Source,
                SpaceKey, Span, StackCount, Stamp, Standing, Standings, Swaps, SyncState, TableRow,
                TypeShare, Verdict, Verification, Zone,
            };
        }
    };
}

pub(crate) use module;
