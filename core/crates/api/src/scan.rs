//! What crosses for the scanner's saved cards: the printings a person saves, the lots that
//! hold the copies, the scans that put them there, the files a tester exports, and the
//! settings a scan session keeps.

use crate::{Money, Problem, ScanSettings, Stamp};

choice! {
    /// What the scanner did with one card, with no help.
    pub enum Decision {
        /// It was sure of the printing, and saved the card.
        Accepted,
        /// It listed the printings the card might be, and saved nothing; a card typed by hand
        /// is recorded so too.
        Asked,
        /// Nothing in its index is the card, and it saved nothing.
        Refused,
    }
}

choice! {
    /// The condition of a copy. The collection file writes it as a code, such as `NM`.
    pub enum Condition {
        /// Near mint, `NM`.
        NearMint,
        /// Lightly played, `LP`.
        LightlyPlayed,
        /// Moderately played, `MP`.
        ModeratelyPlayed,
        /// Heavily played, `HP`.
        HeavilyPlayed,
        /// Damaged, `DMG`.
        Damaged,
    }
}

impl Decision {
    /// The decision as the scan trace writes it, such as `accepted`.
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Accepted => "accepted",
            Decision::Asked => "asked",
            Decision::Refused => "refused",
        }
    }
}

impl Printing {
    /// Whether two printings are one: alike in every field that tells printings apart. A
    /// frame, border, or promo is read from a printing's set and number, so a printing typed
    /// by hand or read from a file without them is the printing a scan names with them.
    pub fn is_same(&self, other: &Printing) -> bool {
        let Printing {
            game,
            card_id,
            name,
            set_code,
            edition,
            collector_number,
            art_variation,
            pitch,
            language,
            frame: _,
            border: _,
            promo: _,
        } = self;
        (
            game,
            card_id,
            name,
            set_code,
            edition,
            collector_number,
            art_variation,
            pitch,
            language,
        ) == (
            &other.game,
            &other.card_id,
            &other.name,
            &other.set_code,
            &other.edition,
            &other.collector_number,
            &other.art_variation,
            &other.pitch,
            &other.language,
        )
    }
}

impl Holding {
    /// Whether two holdings are one: the same printing (`Printing::is_same`), in the same
    /// finish and condition.
    pub fn is_same(&self, other: &Holding) -> bool {
        self.printing.is_same(&other.printing)
            && self.finish == other.finish
            && self.condition == other.condition
    }
}

impl Condition {
    /// Every condition, best first.
    pub const ALL: [Condition; 5] = [
        Condition::NearMint,
        Condition::LightlyPlayed,
        Condition::ModeratelyPlayed,
        Condition::HeavilyPlayed,
        Condition::Damaged,
    ];

    /// The condition as the collection file writes it, such as `NM`.
    pub fn code(self) -> &'static str {
        match self {
            Condition::NearMint => "NM",
            Condition::LightlyPlayed => "LP",
            Condition::ModeratelyPlayed => "MP",
            Condition::HeavilyPlayed => "HP",
            Condition::Damaged => "DMG",
        }
    }
}

record! {
    /// One printing of a card, by what is printed on it.
    ///
    /// Every game prints a name, a set, and a language. Flesh and Blood also prints a card id,
    /// and prints one id in several editions and art variations, so each of those fields takes
    /// part in telling two printings apart. Magic prints neither a card id nor an edition; a
    /// collector tells its printings apart by their frame, border, and whether they are promos,
    /// which follow from the set and number, so they describe a printing and never tell two
    /// apart (`Printing::is_same`).
    pub struct Printing {
        /// The game, such as `fab` or `mtg`.
        pub game: String,
        /// The publisher's id for the card, as printed; absent for a game that prints none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub card_id: Option<String>,
        /// The card's name, as printed.
        pub name: String,
        /// The set's code, as printed.
        pub set_code: String,
        /// The edition, such as `alpha`, `first`, `unlimited`, or `none` for a set printed in
        /// one edition; absent for a game that prints none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub edition: Option<String>,
        /// The collector number, as printed; absent when the card has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub collector_number: Option<String>,
        /// The art or frame variant; absent for the normal art.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub art_variation: Option<String>,
        /// 1, 2, or 3 for a card printed in a pitch triplet; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub pitch: Option<u32>,
        /// An IETF language tag, such as `en`.
        pub language: String,
        /// The frame's design, as Scryfall names it, such as `1993`, `2015`, or `future`;
        /// absent for a game that prints none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub frame: Option<String> = None,
        /// The border's colour, as Scryfall names it, such as `black`, `white`, or
        /// `borderless`; absent for a game that prints none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub border: Option<String> = None,
        /// Whether the printing is a promo, as Scryfall says; absent for a game that marks
        /// none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub promo: Option<bool> = None,
    }
}

record! {
    /// What the copies in one lot share: a printing in one finish and condition.
    pub struct Holding {
        /// The printing.
        pub printing: Printing,
        /// How the copies are made, such as `normal` or `rainbow-foil`.
        pub finish: String,
        /// The copies' condition; absent when the person set none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub condition: Option<Condition>,
    }
}

record! {
    /// A printing with the product id an index names it by, and the item it is a printing of.
    pub struct ProductPrinting {
        /// The product's id.
        pub product_id: String,
        /// The id of the item, the card, the product is a printing of: the release's, where
        /// the printings file names it, and otherwise the game, the name, and in a game that
        /// prints a pitch the pitch, joined by colons, such as `fab:Snatch:1`.
        pub item_id: String,
        /// The printing.
        pub printing: Printing,
    }
}

record! {
    /// An instant as a device's clock gives it, with the offset of the place it was read in,
    /// so that a time is written the same wherever and whenever a file is.
    pub struct Moment {
        /// Milliseconds since 1970-01-01T00:00:00Z.
        pub milliseconds: i64,
        /// Seconds east of UTC, in whole minutes.
        pub utc_offset: i32,
    }
}

record! {
    /// What the scanner decided about one card, to be recorded.
    pub struct NewScan {
        /// What the scanner did with the card.
        pub decision: Decision,
        /// The printing it accepted or listed first, in the session's finish and condition;
        /// absent when it offered none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub offered: Option<Holding>,
        /// The score behind the decision, from 0 to 1; absent when there was none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub score: Option<f64>,
        /// The recognition method and its version; absent when no index was loaded and the
        /// card was typed, which the trace records as `manual`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub method: Option<String>,
    }
}

record! {
    /// One or more copies of one printing in one finish and condition.
    pub struct Lot {
        /// A version 7 UUID made when the lot is first saved, and never changed.
        pub id: String,
        /// What the copies share.
        pub holding: Holding,
        /// How many copies the lot holds, 1 or more.
        pub quantity: u32,
        /// When the lot was first saved, in RFC 3339 to the millisecond with the offset it
        /// was saved in.
        pub first_saved: String,
        /// When a copy last joined or left the lot, in the same form.
        pub last_changed: String,
        /// The newest scan whose copy is in the lot: the copy a correction made from the
        /// lot's row moves. Absent when no scan names the lot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub newest_scan: Option<String>,
    }
}

record! {
    /// One card shown to the scanner: what it decided alone, and what is saved in the end.
    pub struct ScanRecord {
        /// A version 7 UUID made when the card was scanned.
        pub id: String,
        /// When the card was scanned, in RFC 3339 to the millisecond with the offset it was
        /// scanned in.
        pub scanned_at: String,
        /// What the scanner did with the card.
        pub decision: Decision,
        /// The printing the scanner accepted or listed first; absent when it offered none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub offered: Option<Holding>,
        /// The score behind the decision; absent when there was none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub score: Option<f64>,
        /// The recognition method and its version, or `manual`.
        pub method: String,
        /// What the copy is saved as now; absent when nothing is saved.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub saved: Option<Holding>,
        /// The lot the copy is in now; absent when nothing is saved.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub lot_id: Option<String>,
        /// Whether a copy is saved and its printing or finish differs from what the scanner
        /// offered, or the scanner offered nothing.
        pub corrected: bool,
    }
}

record! {
    /// The scanner's saved cards: the lots that hold a copy and every scan, oldest first.
    #[derive(Default)]
    pub struct Saved {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The lots that hold a copy, oldest first; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub lots: Vec<Lot>,
        /// Every scan, oldest first; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub scans: Vec<ScanRecord>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What recording a scan, or moving its copy, gave: the scan.
    #[derive(Default)]
    pub struct Recorded {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The scan recorded or moved; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub scan_id: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What a scan session keeps for the next time the app is opened: how it scans, the
    /// finish and condition new copies are saved with, and whether the first-run screen has
    /// been read. They are the device's own and are never synced.
    pub struct SessionSettings {
        /// The mode, the locks, and how many candidates a scan lists.
        pub scan: ScanSettings,
        /// The finish new copies are saved with.
        pub finish: String,
        /// The condition new copies are saved with; absent when it is not set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub condition: Option<Condition>,
        /// Whether the first-run screen has been read.
        pub welcomed: bool,
    }
}

record! {
    /// A scan session's settings as the local database keeps them: the defaults until a
    /// session keeps its own, and the defaults too when what was kept cannot be read.
    pub struct KeptSettings {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The settings.
        pub settings: SessionSettings,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What a person chooses from when saving a copy of a game's card by hand.
    #[derive(Default)]
    pub struct PrintingChoices {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// Whether the game prints a card id, which a printing typed by hand then needs.
        pub prints_card_id: bool,
        /// The finishes the game prints, the usual one first; empty when the game is unknown.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub finishes: Vec<String>,
        /// The editions the game prints, `none` first; empty for a game that prints none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub editions: Vec<String>,
        /// The conditions a copy can be in, best first.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub conditions: Vec<Condition>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A printings file as it was read: each product's printing, in the order of the
    /// products' ids.
    #[derive(Default)]
    pub struct Printings {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// Each product's printing; empty when there is a problem.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub printings: Vec<ProductPrinting>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// The text of a file the core wrote, such as `collection.csv`.
    pub struct FileText {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The file's text, to be saved as UTF-8 with no byte-order mark.
        pub text: String,
    }
}

record! {
    /// One row of a collection file: copies of one printing in one finish and condition.
    ///
    /// Every layout the core reads gives rows of this one shape. `collection.csv` also gives
    /// its lot's id and times; another app's file gives none of them, and gives the
    /// identifier it holds for the printing, when it holds one.
    pub struct CollectionRow {
        /// The line of the file the row starts on, counted from one, the header being line 1.
        pub line: u32,
        /// The printing, finish, and condition of the copies.
        pub holding: Holding,
        /// How many copies the row holds, 1 or more.
        pub quantity: u32,
        /// What one copy cost, as the file states it, in the currency the file or the person
        /// names; absent when the file states no price, a price of zero, or no currency.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub unit_cost: Option<Money>,
        /// An identifier the file gives the printing, as `<scheme>:<value>`, such as
        /// `scryfall:<id>`; absent when it gives none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub external_id: Option<String>,
        /// The lot's id, as `collection.csv` gives it; absent for another app's file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub lot_id: Option<String>,
        /// When the lot was first saved, as `collection.csv` writes it; absent for another
        /// app's file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub first_saved: Option<String>,
        /// When a copy last joined or left the lot, as `collection.csv` writes it; absent for
        /// another app's file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub last_changed: Option<String>,
    }
}

record! {
    /// A collection file read into rows, with a problem for every row that could not be read.
    #[derive(Default)]
    pub struct Collection {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The layout the file was read in, such as `collection_csv` or `manabox`; absent when
        /// no layout the core reads fits its header.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub layout: Option<String>,
        /// The rows that could be read, in the order of the file; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub rows: Vec<CollectionRow>,
        /// How many rows held no copies and were left out: a count of zero, or, in another
        /// app's file, no count at all.
        #[serde(default)]
        pub skipped_empty: u32,
        /// What went wrong, as codes and parameters, one for every row that could not be
        /// read; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What a collection import, a run of it again, or its undoing did: the import, how its
    /// rows were matched, and how many copies the step added or took back.
    ///
    /// The counts are of the import's rows as they stand after the step. Each row's outcome
    /// is a row of the sync kind `import_rows`.
    #[derive(Default)]
    pub struct Imported {
        /// The core's version, and the release the rows were matched against.
        pub stamp: Stamp,
        /// The import's id; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub import_id: Option<String>,
        /// The layout the file was read in, such as `manabox`; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub layout: Option<String>,
        /// The rows matched to a printing or a card, whose copies are in the collection.
        pub matched: u32,
        /// The rows whose name fits more than one card.
        pub ambiguous: u32,
        /// The rows that match nothing in the release.
        pub unmatched: u32,
        /// The rows that could not be read.
        pub unreadable: u32,
        /// The rows of another game than the import's.
        pub other_game: u32,
        /// The file's rows that held no copies and were left out.
        #[serde(default)]
        pub skipped_empty: u32,
        /// How many copies the step added, or, when it undid the import, took back.
        pub copies: u32,
        /// What the file said that was not read, kept with the import, such as a column no
        /// layout knows or prices in a currency the file does not name; empty when there is
        /// nothing.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub warnings: Vec<Problem>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What a count of a lot's copies, or a move of them, wrote in the ledger.
    #[derive(Default)]
    pub struct Booked {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The ledger transaction written; absent when nothing needed writing, or when there
        /// is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub transaction_id: Option<String>,
        /// The lot the copies are in after the change: the lot counted, or the lot a move
        /// took them to; absent when a move took them out of the collection, or when there
        /// is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub lot_id: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
