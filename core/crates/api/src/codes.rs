//! Every code the core can return, with its severity and the parameters it carries.
//!
//! The words for a code live in the message files, keyed by the code's text; this list, the
//! published list in the results contract, and the English message file are held equal by a
//! test.

use crate::Severity;

macro_rules! codes {
    ( $( $(#[$meta:meta])* $variant:ident = $text:literal, $severity:ident, [ $( $param:literal ),* ]; )* ) => {
        /// A code for a problem or a query error.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Code {
            $( $(#[$meta])* $variant, )*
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

    RecognitionIndexInvalid = "recognition.index_invalid", Error, ["what"];
    RecognitionIndexMissing = "recognition.index_missing", Error, ["name"];
    RecognitionFingerprintSize = "recognition.fingerprint_size", Error, ["size", "expected"];
    RecognitionMethodUnknown = "recognition.method_unknown", Error, ["method"];

    CryptoMalformed = "crypto.malformed", Error, ["what"];
    CryptoCannotOpen = "crypto.cannot_open", Error, ["what"];
    CryptoWordsInvalid = "crypto.words_invalid", Error, [];
    CryptoKeyUnknown = "crypto.key_unknown", Error, ["key_id"];
    CryptoNoRandomness = "crypto.no_randomness", Error, [];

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

    ImportsDetailedLogsOff = "imports.detailed_logs_off", Warning, [];
}
