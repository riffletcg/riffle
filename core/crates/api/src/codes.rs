//! Every code the core can return, with its severity and the parameters it carries.
//!
//! The words for a code live in the message files, keyed by the code's text; this list, the
//! published list in the results contract, and the English message file are held equal by a
//! test.

use crate::Severity;

macro_rules! codes {
    ( $( $(#[$meta:meta])* $variant:ident = $text:literal, $severity:ident, [ $( $param:literal ),* ]; )* ) => {
        /// A code for a problem or a query error. Each variant is documented with its text,
        /// under which the message files hold its words.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Code {
            $( #[doc = concat!("`", $text, "`\n")] $(#[$meta])* $variant, )*
        }

        impl Code {
            /// Every code, in the order of the contract.
            pub const ALL: &[Code] = &[ $( Code::$variant ),* ];

            /// The code as it appears in a result and as the key of its message.
            pub fn as_str(self) -> &'static str {
                match self { $( Code::$variant => $text, )* }
            }

            /// How much a problem with this code matters.
            pub fn severity(self) -> Severity {
                match self { $( Code::$variant => Severity::$severity, )* }
            }

            /// The names of the parameters a result with this code carries.
            pub fn params(self) -> &'static [&'static str] {
                match self { $( Code::$variant => &[ $( $param ),* ], )* }
            }
        }
    };
}

codes! {
    /// The core is older than the data: a newer format document, a rule, or a search field
    /// it does not know. The list is not checked.
    UpdateRequired = "update_required", Error, ["what", "name"];

    ListUnknownGame = "list.unknown_game", Error, ["game"];
    ListUnreadableLine = "list.unreadable_line", Error, ["text"];
    ListCountTooLarge = "list.count_too_large", Error, ["text"];
    ListZeroCount = "list.zero_count", Warning, ["name"];

    ListNameUnknown = "list.name_unknown", Error, ["name"];
    ListNameAmbiguous = "list.name_ambiguous", Error, ["name", "count"];
    ListPrintingUnknown = "list.printing_unknown", Warning, ["name", "set_code", "collector_number"];
    ListPrintingMismatch = "list.printing_mismatch", Warning, ["name", "set_code", "collector_number"];
    ListPrintingAmbiguous = "list.printing_ambiguous", Warning, ["name", "set_code", "collector_number", "count"];
    /// A line names an edition of a set and number that the release lacks; it was matched to
    /// the card its other printings there are, with those printings to choose from.
    ListEditionUnknown = "list.edition_unknown", Warning, ["name", "edition", "set_code", "collector_number"];
    ListExternalIdUnknown = "list.external_id_unknown", Warning, ["external_id"];

    FormatInvalid = "format.invalid", Error, [];
    FormatWrongGame = "format.wrong_game", Error, ["game", "format_game"];

    CheckUnresolved = "check.unresolved", Error, ["name"];
    CheckItemMissing = "check.item_missing", Error, ["name"];
    CheckSectionTooSmall = "check.section_too_small", Error, ["section", "count", "minimum"];
    CheckSectionTooLarge = "check.section_too_large", Error, ["section", "count", "maximum"];
    CheckOutsidePool = "check.outside_pool", Error, ["name"];
    CheckLegalityUnknown = "check.legality_unknown", Error, ["name", "format", "market"];
    CheckNotLegal = "check.not_legal", Error, ["name", "format", "market"];
    CheckBanned = "check.banned", Error, ["name", "format", "market"];
    CheckRestricted = "check.restricted", Error, ["name", "count"];
    CheckTooManyCopies = "check.too_many_copies", Error, ["name", "count", "maximum"];
    CheckTooFew = "check.too_few", Error, ["scope", "what", "count", "minimum"];
    CheckTooMany = "check.too_many", Error, ["scope", "what", "count", "maximum"];
    CheckTooManyPoints = "check.too_many_points", Error, ["scope", "what", "points", "maximum"];
    CheckTooFewPoints = "check.too_few_points", Error, ["scope", "what", "points", "minimum"];
    CheckPointsUnknown = "check.points_unknown", Error, ["name"];
    CheckOutsideIdentity = "check.outside_identity", Error, ["name", "outside"];

    QueryUnknownGame = "query.unknown_game", Error, ["game"];
    QueryUnknownField = "query.unknown_field", Error, ["field"];
    QueryMissingValue = "query.missing_value", Error, ["field"];
    QueryOperatorNotAllowed = "query.operator_not_allowed", Error, ["field", "operator"];
    QueryNotANumber = "query.not_a_number", Error, ["field", "value"];
    QueryNotADate = "query.not_a_date", Error, ["field", "value"];
    QueryUnknownValue = "query.unknown_value", Error, ["field", "value"];
    QueryUnclosedQuote = "query.unclosed_quote", Error, [];
    QueryUnclosedGroup = "query.unclosed_group", Error, [];
    QueryUnexpectedClose = "query.unexpected_close", Error, [];
    QueryMissingTerm = "query.missing_term", Error, ["after"];
    QueryTooDeep = "query.too_deep", Error, ["maximum"];

    MathOutOfRange = "math.out_of_range", Error, ["name", "value", "maximum"];
    MathTooLarge = "math.too_large", Error, ["name", "value", "maximum"];
    MathCostUnreadable = "math.cost_unreadable", Error, ["symbol"];

    PairingsRatesInvalid = "pairings.rates_invalid", Error, ["win", "draw", "loss"];
    PairingsFloorInvalid = "pairings.floor_invalid", Error, ["floor"];
    PairingsRunsNeeded = "pairings.runs_needed", Error, ["minimum"];
    PairingsUnknownGame = "pairings.unknown_game", Error, ["game"];

    RecognitionIndexInvalid = "recognition.index_invalid", Error, ["what"];
    RecognitionIndexMissing = "recognition.index_missing", Error, ["name"];
    RecognitionFingerprintSize = "recognition.fingerprint_size", Error, ["size", "expected"];
    RecognitionMethodUnknown = "recognition.method_unknown", Error, ["method"];
    /// A method was given the wrong kind of picture: a file where it reads pixels and
    /// corners, or pixels where it reads a file.
    RecognitionPictureKind = "recognition.picture_kind", Error, ["method", "needs"];
    RecognitionPictureInvalid = "recognition.picture_invalid", Error, ["what"];

    CryptoMalformed = "crypto.malformed", Error, ["what"];
    CryptoCannotOpen = "crypto.cannot_open", Error, ["what"];
    CryptoWordsInvalid = "crypto.words_invalid", Error, [];
    CryptoKeyUnknown = "crypto.key_unknown", Error, ["key_id"];
    CryptoNoRandomness = "crypto.no_randomness", Error, [];
    /// A new passphrase is shorter or longer than a passphrase may be, counted in characters
    /// after its letters are put in one Unicode form.
    CryptoPassphraseLength = "crypto.passphrase_length", Error, ["least", "most"];

    StoreUnavailable = "store.unavailable", Error, ["detail"];
    StoreWrongSpace = "store.wrong_space", Error, ["space_id"];

    SyncUnknownOperation = "sync.unknown_operation", Error, ["entity", "operation"];
    SyncInvalidFields = "sync.invalid_fields", Error, ["entity"];
    SyncRowMissing = "sync.row_missing", Error, ["entity", "row_id"];
    SyncRowExists = "sync.row_exists", Error, ["entity", "row_id"];
    SyncNotEnough = "sync.not_enough", Error, ["holding_id", "held", "wanted"];
    SyncLotConsumed = "sync.lot_consumed", Error, ["holding_id"];
    SyncLotHoldsCopies = "sync.lot_holds_copies", Error, ["holding_id", "held"];
    SyncQueueNotEmpty = "sync.queue_not_empty", Error, ["count"];
    SyncUnreadable = "sync.unreadable", Error, ["entity", "row_id"];
    SyncSpaceFull = "sync.space_full", Error, [];
    SyncNotReadable = "sync.not_readable", Error, [];
    SyncRowMalformed = "sync.row_malformed", Error, [];

    ImportsDetailedLogsOff = "imports.detailed_logs_off", Warning, [];

    /// A ledger line that names neither a lot with a whole quantity other than zero nor only
    /// an account, or whose amount runs against its copies.
    LedgerEntryInvalid = "ledger.entry_invalid", Error, [];
    LedgerAmountInvalid = "ledger.amount_invalid", Error, ["value"];
    LedgerCurrencyInvalid = "ledger.currency_invalid", Error, ["value"];
    LedgerDateInvalid = "ledger.date_invalid", Error, ["value"];
    /// Some lines state money and others do not, so the transaction cannot be balanced.
    LedgerMoneyPartial = "ledger.money_partial", Error, [];
    LedgerUnbalanced = "ledger.unbalanced", Error, ["currency", "sum"];
    /// A transaction took more copies from a lot than the ledger gives it; the copies past
    /// what it held have no known cost.
    LedgerLotShort = "ledger.lot_short", Warning, ["holding_id", "short"];

    ScanAcceptedWithoutPrinting = "scan.accepted_without_printing", Error, [];
    ScanUnknownScan = "scan.unknown_scan", Error, ["scan_id"];
    ScanTimeInvalid = "scan.time_invalid", Error, ["milliseconds", "utc_offset"];
    ScanRowUnreadable = "scan.row_unreadable", Error, ["entity", "row_id"];
    ScanSettingsUnreadable = "scan.settings_unreadable", Error, [];
    ScanUnknownGame = "scan.unknown_game", Error, ["game"];
    ScanPrintingsInvalid = "scan.printings_invalid", Error, ["detail"];

    /// The header of a collection file fits no layout the core reads; nothing is read.
    CollectionLayoutUnknown = "collection.layout_unknown", Error, ["header"];
    /// A column the file's layout does not know; it is not read.
    CollectionColumnUnknown = "collection.column_unknown", Warning, ["column"];
    CollectionFieldCount = "collection.field_count", Error, ["count", "expected"];
    CollectionUnclosedQuote = "collection.unclosed_quote", Error, [];
    CollectionValueMissing = "collection.value_missing", Error, ["column"];
    CollectionValueUnreadable = "collection.value_unreadable", Error, ["column", "value"];
    /// A row of sealed product, which a collection of cards does not hold; it is left out.
    CollectionSealedSkipped = "collection.sealed_skipped", Warning, ["name"];
    /// A column of prices whose currency neither the file nor the person names; the prices
    /// are not read.
    CollectionCurrencyUnknown = "collection.currency_unknown", Warning, ["column"];
    /// The same file was imported for the same game already, and that import stands.
    CollectionImportExists = "collection.import_exists", Error, ["import_id"];
    CollectionImportUnknown = "collection.import_unknown", Error, ["import_id"];
    CollectionImportUndone = "collection.import_undone", Error, ["import_id"];
    CollectionRowUnknown = "collection.row_unknown", Error, ["import_id", "row"];
    /// The row matched a card, or none, or could not be read, so it waits for no choice.
    CollectionRowNotWaiting = "collection.row_not_waiting", Error, ["row"];
    CollectionChoiceNotOffered = "collection.choice_not_offered", Error, ["row", "item_id"];
}
