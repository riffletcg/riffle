//! A collection's money: the ledger's transactions as the local database keeps them, and
//! the gains and losses worked out from them.
//!
//! A transaction is a row of the sync kind `ledger_transactions`. It crosses as the text of
//! a JSON object, as every row does, so [`LedgerTransaction`] and [`LedgerEntry`] are its
//! shape for the crates that read and write it, not records of their own. Money is a
//! decimal written as text with at most six places, beside the code of its currency, and is
//! never a floating-point number. The contract is `core/contracts/sync/README.md`.

use serde::{Deserialize, Serialize};

use crate::{Holding, Problem, Stamp};

/// A ledger transaction: what it adds to and takes from each lot, and what money moved.
///
/// Every entry that states money states it in all of the transaction's entries or none, and
/// a transaction that states money sums to zero in each currency it touches.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LedgerTransaction {
    /// The operation that wrote it, such as `acquire` or `dispose`; the core sets it from the
    /// operation when the transaction is applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The day it happened, `YYYY-MM-DD`, in the place it happened.
    #[serde(default)]
    pub date: String,
    /// When it was recorded, in RFC 3339 to the millisecond with the offset it was recorded
    /// in, when a device recorded it as it happened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_at: Option<String>,
    /// What it adds to and takes from lots, and the money that moved.
    pub entries: Vec<LedgerEntry>,
    /// The person's note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The scan whose copy it moves, when the scanner wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_id: Option<String>,
    /// The collection import it belongs to, when an import wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_id: Option<String>,
    /// Whether it was worked out rather than recorded, such as a sale the platform inferred
    /// from an export that changed a lot's copies and money on one day.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inferred: bool,
}

/// Whether a flag is unset, so that it is left out of the JSON.
fn is_false(flag: &bool) -> bool {
    !flag
}

/// One line of a ledger transaction: copies added to or taken from a lot, or money posted to
/// an account.
///
/// A line names a lot with a whole `qty` other than zero, positive for copies added, or it
/// names only an account. A line that adds copies states their cost; one that takes copies
/// states what was got for them; one that names only an account states the money posted to
/// it, positive when the account gains it. A line with no `amount` states no money: its
/// money is unknown, never zero. The cost of each copy is the amount over the quantity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LedgerEntry {
    /// The lot the copies are added to or taken from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holding_id: Option<String>,
    /// How many copies: positive when added, negative when taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qty: Option<i64>,
    /// The account the line posts to: a row of `ledger_accounts`, such as the person's cash
    /// or a counterparty. A line that names a lot posts to the inventory, and may name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// The money, as a decimal with at most six places, negative when it leaves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    /// The code of the money's currency, such as `USD`, or of an in-game currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// The amount in the space's home currency, fixed on the day the money moved: the
    /// copies' basis when they are added, and what was got for them when they are taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis_home: Option<String>,
    /// The code of the space's home currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_currency: Option<String>,
    /// The rate the home amount was worked out at, as a decimal with at most eight places.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<String>,
    /// Where the rate came from, such as `ecb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_source: Option<String>,
    /// The day of the rate, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_date: Option<String>,
    /// For copies added, the day they were first acquired, when that was before the
    /// transaction, such as copies an opening balance or a trade brings in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquired_on: Option<String>,
    /// For copies taken, the transaction that acquired the ones taken, when the person says
    /// which copies they were; otherwise the oldest go first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquired_in: Option<String>,
}

impl LedgerTransaction {
    /// What the transaction adds to and takes from each lot, in order.
    pub fn lots(&self) -> impl Iterator<Item = (&str, i64)> {
        let lots = self.entries.iter();
        lots.filter_map(|entry| Some((entry.holding_id.as_deref()?, entry.qty?)))
    }
}

record! {
    /// An amount of money in one currency, as a decimal with at most six places.
    pub struct Money {
        /// The amount, such as `12.5` or `-0.001`.
        pub amount: String,
        /// The code of its currency, such as `USD`.
        pub currency: String,
    }
}

record! {
    /// Copies of one acquisition taken from a lot by one transaction: what they cost, what
    /// was got for them, and the gain or loss, all in one currency.
    ///
    /// The currency is the space's home currency where both the acquisition and the
    /// transaction that took the copies fixed an amount in it, and otherwise the currency
    /// each was paid in. A figure the ledger does not hold is absent, never zero, and a gain
    /// is given only where the cost and what was got are known in the same currency.
    pub struct LotGain {
        /// The transaction that took the copies.
        pub transaction_id: String,
        /// The lot they were taken from.
        pub holding_id: String,
        /// What the lot's copies share, which names the card; absent when the gains were
        /// worked out from transactions alone, which do not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub holding: Option<Holding>,
        /// The transaction that acquired them; absent when the ledger holds no acquisition
        /// for them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub acquired_in: Option<String>,
        /// The day they were acquired, `YYYY-MM-DD`; absent when the ledger does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub acquired_on: Option<String>,
        /// The day they were taken, `YYYY-MM-DD`.
        pub disposed_on: String,
        /// How many copies.
        pub quantity: u32,
        /// What they cost; absent when unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub cost: Option<Money>,
        /// What was got for them; absent when unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub proceeds: Option<Money>,
        /// What was got less what they cost; absent when either is unknown or they are in
        /// different currencies.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub gain: Option<Money>,
        /// Whether they were held for more than a year; absent when the day they were
        /// acquired is unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub long_term: Option<bool>,
    }
}

record! {
    /// The gains and losses of one year in one currency, over the copies held for a year or
    /// less, or for more, whose gain is known.
    pub struct GainTotal {
        /// The year the copies were taken in.
        pub year: i32,
        /// The code of the currency.
        pub currency: String,
        /// Whether these are the copies held for more than a year; null for the copies
        /// whose day of purchase is unknown, which are totalled apart.
        pub long_term: Option<bool>,
        /// How many copies.
        pub quantity: u32,
        /// What was got for them.
        pub proceeds: String,
        /// What they cost.
        pub cost: String,
        /// What was got less what they cost.
        pub gain: String,
    }
}

record! {
    /// The gains and losses of a ledger: one line for the copies of each acquisition each
    /// transaction took, and the totals of each year and currency.
    #[derive(Default)]
    pub struct Gains {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The copies taken, in the order they were taken; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub lots: Vec<LotGain>,
        /// The totals, by year, then currency, then held a year or less before more; empty
        /// when no gain is known.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub totals: Vec<GainTotal>,
        /// What went wrong, as codes and parameters: a transaction that could not be read,
        /// which is left out, or one that took more copies than its lot held; empty when
        /// nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_json, to_json};

    #[test]
    fn a_transaction_keeps_its_inferred_mark_and_leaves_it_out_when_unset() {
        let inferred = r#"{"date":"2026-11-30","entries":[{"account_id":"cash"}],"inferred":true}"#;
        let read: LedgerTransaction = from_json(inferred).unwrap();
        assert!(read.inferred);
        assert_eq!(to_json(&read), inferred);
        let recorded: LedgerTransaction = from_json(r#"{"entries":[]}"#).unwrap();
        assert!(!to_json(&recorded).contains("inferred"));
    }
}
