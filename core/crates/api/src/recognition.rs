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
        /// The set's code, as printed, such as `MH3`; absent when it was not legible.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub code: Option<String>,
        /// The collector number, as printed; absent when it was not legible.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub number: Option<String>,
        /// The language's code, such as `en`; absent when it was not legible.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub language: Option<String>,
    }
}

record! {
    /// What the lines of text read from a card show of its printing.
    pub struct Printed {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// What the lines show of the printing.
        pub signals: Signals,
    }
}

impl Printed {
    /// Stamp what the lines of a card's text show.
    pub fn new(signals: Signals) -> Self {
        Self {
            stamp: Stamp::default(),
            signals,
        }
    }
}

record! {
    /// A scan session's settings: its mode, its locks, and how many candidates a scan lists.
    pub struct ScanSettings {
        /// What a scan does when the best candidate's lead is thin.
        pub mode: ScanMode,
        /// The set code every scan is locked to; absent when there is no lock.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub set_lock: Option<String>,
        /// The language every scan is locked to; absent when there is no lock.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub language_lock: Option<String>,
        /// How many of the best candidates a scan lists.
        pub candidates: u32,
    }
}

record! {
    /// One product the card might be.
    ///
    /// `picture` is how alike the fingerprints are, from 0 to 1. `score` joins it with the
    /// text that was read. `excluded` says why a candidate was set aside, when it was.
    pub struct Candidate {
        /// The product's id.
        pub product_id: String,
        /// The finish of the product's best entry.
        pub finish: String,
        /// The illustration's id; absent when the index holds none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub illustration_id: Option<String>,
        /// The set code printed on the product; absent when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_code: Option<String>,
        /// The collector number printed on the product; absent when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_number: Option<String>,
        /// The product's language, such as `en`.
        pub lang: String,
        /// How alike the fingerprints are, from 0 to 1.
        pub picture: f64,
        /// The likeness joined with the text that was read, from 0 to 1.
        pub score: f64,
        /// Why the candidate was set aside; absent when it was not.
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
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// What the scan concluded.
        pub outcome: Outcome,
        /// Why the scan was not accepted; absent when it was, or when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reason: Option<ScanReason>,
        /// The product the card is; absent unless the scan was accepted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub product_id: Option<String>,
        /// The finish of the product's best entry; absent unless the scan was accepted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub finish: Option<String>,
        /// The best candidate's score, from 0 to 1; 0 when there is none.
        pub score: f64,
        /// The best candidate's lead over the next product.
        pub margin: f64,
        /// The score the index requires a candidate to reach.
        pub threshold: f64,
        /// The lead the index requires the best candidate to have to be accepted without asking.
        pub required_margin: f64,
        /// The method that made the index's fingerprints; absent when no index was read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub model_version: Option<String>,
        /// The candidates the scan lists; empty when it lists none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub candidates: Vec<Candidate>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What an index says about itself.
    pub struct IndexInfo {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The game the index is for; absent when it could not be read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub game: Option<String>,
        /// The method that made the fingerprints; absent when the index could not be read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub model_version: Option<String>,
        /// How fingerprints are compared; absent when the index could not be read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub metric: Option<String>,
        /// The length of every fingerprint, in bytes; 0 when the index could not be read.
        pub fingerprint_bytes: u32,
        /// How many entries the index holds; 0 when it could not be read.
        pub entries: u32,
        /// What went wrong, as codes and parameters; empty when nothing did.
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
        /// The game the index is for.
        pub game: String,
        /// The data release the index is built from; absent when it names none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub release: Option<String>,
        /// The method and version that made the fingerprints.
        pub model_version: String,
        /// How fingerprints are compared, `hamming` or `cosine`.
        pub metric: String,
        /// The length of every fingerprint, in bytes.
        pub fingerprint_bytes: u32,
        /// The score a candidate must reach to be the card, from 0 to 1.
        pub threshold: f64,
        /// The lead over the next product the best candidate needs to be accepted without asking.
        pub margin: f64,
        /// How much the picture's likeness counts in a score, above 0.
        pub picture_weight: f64,
        /// How much a printed code that was read counts in a score, 0 or more.
        pub code_weight: f64,
        /// How much a collector number that was read counts in a score, 0 or more.
        pub number_weight: f64,
        /// How much a language that was read counts in a score, 0 or more.
        pub language_weight: f64,
        /// Whether a printed code that was read rules out every printing with another code.
        pub code_vetoes: bool,
    }
}

record! {
    /// One entry of an index: a product in one finish, what is printed on it, and the
    /// fingerprint of its picture as text.
    pub struct IndexEntry {
        /// The product's id.
        pub product_id: String,
        /// The illustration's id; absent when the printing has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub illustration_id: Option<String>,
        /// The finish, such as `nonfoil` or `foil`.
        pub finish: String,
        /// The set code printed on the card; absent when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_code: Option<String>,
        /// The collector number printed on the card; absent when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub printed_number: Option<String>,
        /// The language, such as `en`.
        pub lang: String,
        /// The fingerprint of the picture, as base64url text.
        pub fingerprint: String,
    }
}

record! {
    /// An index as the bytes of its file.
    pub struct BuiltIndex {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The bytes of the index's file; empty when there is a problem.
        pub bytes: Vec<u8>,
        /// What went wrong, as codes and parameters; empty when nothing did.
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
        /// The card's product; absent for a card the index does not hold.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub truth: Option<String>,
        /// The product that scored best; absent when none did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub best: Option<String>,
        /// The best product's score.
        pub score: f64,
        /// The best product's lead over the next product.
        pub margin: f64,
    }
}

record! {
    /// A threshold and margin measured on labelled cards, and how many of the cards they
    /// accept rightly and wrongly. Both are absent when no card was ranked rightly, since
    /// nothing can be measured then.
    pub struct Calibration {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The threshold measured, from 0 to 1; absent when no card was ranked rightly.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub threshold: Option<f64>,
        /// The margin measured; absent when no card was ranked rightly.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub margin: Option<f64>,
        /// How many of the cards the threshold and margin accept as their own product.
        pub accepted_right: u32,
        /// How many of the cards they accept as a product the card is not.
        pub accepted_wrong: u32,
    }
}

record! {
    /// A point in a picture, in pixels from its top-left corner: `x` to the right and `y`
    /// down. The pixel in column `i` and row `j` covers `i` to `i + 1` and `j` to `j + 1`.
    pub struct Corner {
        /// How far to the right.
        pub x: f64,
        /// How far down.
        pub y: f64,
    }
}

record! {
    /// A picture's pixels and the outline of the card in it, which a method that
    /// fingerprints the card itself, not the picture's file, reads.
    pub struct CardPicture {
        /// The picture's width in pixels.
        pub width: u32,
        /// The picture's height in pixels.
        pub height: u32,
        /// Red, green, blue, and alpha, one byte each, for every pixel, a row at a time from
        /// the top, with nothing between rows.
        pub pixels: Vec<u8>,
        /// The card's four corners in the picture, in any order. A card that fills the
        /// picture has the picture's own corners.
        pub corners: Vec<Corner>,
    }
}

record! {
    /// What a photograph of a card gives a scan: its fingerprint as text, made by the
    /// method its index names; what the lines of its printed text show; and `reader`, the
    /// method the fingerprint was made by, which a scan records.
    pub struct PhotoReading {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The fingerprint, as base64url text without padding; absent when it could not be made.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fingerprint: Option<String>,
        /// What the lines of the card's printed text show.
        pub signals: Signals,
        /// The fingerprint's method, such as `exact-bytes-1`; absent when no index named one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reader: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
