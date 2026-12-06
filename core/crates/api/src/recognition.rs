//! What crosses for recognition: what a card's picture and printed text gave, and what the
//! core decided from them.

use crate::{Problem, Stamp};

choice! {
    /// What the scanner does when the best candidate's lead is thin.
    pub enum ScanMode {
        /// Show the candidates and let the person choose.
        Ask,
        /// Take the best candidate.
        FirstMatch,
    }
}

choice! {
    /// What a scan concluded.
    pub enum Outcome {
        /// The best candidate is the card.
        Accept,
        /// The candidates are shown and the person chooses.
        Ask,
        /// Nothing in the index is the card.
        Refuse,
    }
}

choice! {
    /// Why a scan was not accepted, or why a candidate was set aside.
    pub enum ScanReason {
        /// The best candidate does not lead the next by the index's margin.
        ThinMargin,
        /// The printed code that was read names a different printing.
        CodeVeto,
        /// One of the session's locks rules the candidate out.
        Lock,
        /// No candidate reaches the index's threshold.
        NoMatch,
    }
}

record! {
    /// The text a platform's reader found on a card, each part absent when it was not legible.
    pub struct Signals {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub number: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub language: Option<String>,
    }
}

record! {
    /// A scan session's settings: its mode, its locks, and how many candidates a scan lists.
    pub struct ScanSettings {
        pub mode: ScanMode,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub set_lock: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub language_lock: Option<String>,
        pub candidates: u32,
    }
}

record! {
    /// One product the card might be.
    ///
    /// `picture` is how alike the fingerprints are, from 0 to 1. `score` joins it with the
    /// text that was read. `excluded` says why a candidate was set aside, when it was.
    pub struct Candidate {
        pub product_id: String,
        pub finish: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub illustration_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_number: Option<String>,
        pub lang: String,
        pub picture: f64,
        pub score: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub excluded: Option<ScanReason>,
    }
}

record! {
    /// What the core decided about one card, with the numbers it decided by.
    ///
    /// `score` is the best candidate's, `margin` its lead over the next product, and
    /// `threshold` and `required_margin` the index's bars that they were held against.
    pub struct Scan {
        pub stamp: Stamp,
        pub outcome: Outcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reason: Option<ScanReason>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub product_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub finish: Option<String>,
        pub score: f64,
        pub margin: f64,
        pub threshold: f64,
        pub required_margin: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub model_version: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub candidates: Vec<Candidate>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What an index says about itself.
    pub struct IndexInfo {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub game: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub model_version: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub metric: Option<String>,
        pub fingerprint_bytes: u32,
        pub entries: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What an index is built with: the game and model, how fingerprints are compared, and
    /// the numbers a scan is decided by, which are measured on labelled photographs.
    ///
    /// `metric` is `hamming`, for fingerprints compared bit by bit, or `cosine`, for
    /// fingerprints whose bytes are signed components of a vector. A weight says how much
    /// a reading counts in a candidate's score beside the others that were read.
    pub struct IndexSpec {
        pub game: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub release: Option<String>,
        pub model_version: String,
        pub metric: String,
        pub fingerprint_bytes: u32,
        pub threshold: f64,
        pub margin: f64,
        pub picture_weight: f64,
        pub code_weight: f64,
        pub number_weight: f64,
        pub language_weight: f64,
        pub code_vetoes: bool,
    }
}

record! {
    /// One entry of an index: a product in one finish, what is printed on it, and the
    /// fingerprint of its picture as text.
    pub struct IndexEntry {
        pub product_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub illustration_id: Option<String>,
        pub finish: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_number: Option<String>,
        pub lang: String,
        pub fingerprint: String,
    }
}

record! {
    /// An index as the bytes of its file.
    pub struct BuiltIndex {
        pub stamp: Stamp,
        pub bytes: Vec<u8>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Where counting a stack of cards stands, carried from one camera frame to the next.
    ///
    /// A card counts once it has held steady for `steady_frames` frames in a row, and not
    /// again until the view changes: another card comes in, or the card leaves. A second copy
    /// of the same card in a row counts only when the person taps.
    pub struct StackCount {
        /// How many frames in a row must agree before a card counts.
        pub steady_frames: u32,
        /// Whether the last frame showed a card.
        pub card: bool,
        /// The product the scanner offered for the card in view, absent when it offered none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub offered: Option<String>,
        /// How many frames in a row have shown the same.
        pub run: u32,
        /// Whether what is in view has been counted.
        pub counted: bool,
        /// Whether the last frame is the one to act on.
        pub counts: bool,
    }
}

record! {
    /// One labelled card shown to an index that does not hold its photograph.
    ///
    /// `truth` is the card's product, absent for a card the index does not hold. `best` is
    /// the product that scored best, absent when none did; `score` is its score and `margin`
    /// its lead over the next product, from an index whose threshold and margin are 0.
    pub struct Probe {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub truth: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub best: Option<String>,
        pub score: f64,
        pub margin: f64,
    }
}

record! {
    /// A threshold and margin measured on labelled cards, and how many of the cards they
    /// accept rightly and wrongly. Both are absent when no card was ranked rightly, since
    /// nothing can be measured then.
    pub struct Calibration {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub threshold: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub margin: Option<f64>,
        pub accepted_right: u32,
        pub accepted_wrong: u32,
    }
}

record! {
    /// What a photograph of a card gives a scan: its fingerprint as text, made by the
    /// method its index names; what the lines of its printed text show; and `reader`, the
    /// method the fingerprint was made by, which a scan records.
    pub struct PhotoReading {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fingerprint: Option<String>,
        pub signals: Signals,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reader: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
