//! The kinds of data and the operations each takes.
//!
//! A row is appended or versioned. An appended row is written once and never conflicts: a
//! ledger transaction, or a version of a list. Every other row is versioned, an import and
//! its rows among them: the service accepts a change to it only on the version the change
//! was made on.

/// The ledger's transactions. A lot's quantity is the sum of what they add and take.
pub const LEDGER: &str = "ledger_transactions";
/// The saved versions of lists.
pub const LIST_VERSIONS: &str = "list_versions";
/// The lots of a collection.
pub const HOLDINGS: &str = "holdings";
/// The collection files a person imported: each one's game, layout, hash, and times.
pub const IMPORTS: &str = "imports";
/// The rows of an imported file, each with what it was matched to.
pub const IMPORT_ROWS: &str = "import_rows";

/// The operation that writes a new row.
pub const CREATE: &str = "create";
/// The operation that changes some of a versioned row's fields.
pub const SET_FIELDS: &str = "set_fields";
/// The operation that deletes a versioned row.
pub const DELETE: &str = "delete";

const APPENDED: [(&str, &[&str]); 2] = [
    (
        LEDGER,
        &[
            "acquire",
            "dispose",
            "trade",
            "fee",
            "split",
            "merge",
            "adjust",
            "transfer",
            "opening_balance",
        ],
    ),
    (LIST_VERSIONS, &["new_version"]),
];
const VERSIONED: [&str; 4] = [CREATE, SET_FIELDS, "move", DELETE];
/// The ledger operations that use up the lots they take from.
const CONSUMING: [&str; 2] = ["split", "merge"];

fn operations(entity: &str) -> &'static [&'static str] {
    let appended = APPENDED.iter().find(|(appended, _)| *appended == entity);
    appended.map_or(&VERSIONED, |(_, operations)| operations)
}

/// Whether an entity's rows are appended.
pub fn appended(entity: &str) -> bool {
    APPENDED.iter().any(|(appended, _)| *appended == entity)
}

/// Whether an entity takes an operation.
pub fn known(entity: &str, operation: &str) -> bool {
    operations(entity).contains(&operation)
}

/// Whether a ledger operation uses up the lots it takes from.
pub fn consuming(operation: &str) -> bool {
    CONSUMING.contains(&operation)
}
