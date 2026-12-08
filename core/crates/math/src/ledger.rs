//! A collection's money: whether a ledger transaction is well formed and balances, and the
//! gains and losses of the copies a ledger's transactions took, by lot.
//!
//! Copies are booked in layers: each acquisition adds a layer to its lot, with the copies'
//! cost and the day they were acquired. A transaction that takes copies takes the layer its
//! line names (specific identification) and otherwise the oldest layers first (first in,
//! first out), the default the design gives for the United States. A split, a merge, a
//! transfer, or an adjustment moves the layers it takes to the lots it adds to, at the same
//! cost; copies such a move takes and puts nowhere leave the ledger without a sale. Every
//! other transaction that takes copies disposes of them, and what its line states is what
//! was got for them.
//!
//! Money is whole millionths. A layer taken in part carries its share of the cost left in
//! it, to the nearest millionth, a half going to the even one; a sale's proceeds are shared
//! over the layers it takes the same way, so the parts always sum to the whole.

use std::collections::{BTreeMap, HashMap};

use riffle_core_api::{
    Code, GainTotal, Gains, LedgerEntry, LedgerTransaction, LotGain, Money, Problem, Record, Stamp,
    Value, from_json,
};

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::money::{Day, PLACES, RATE_PLACES, currency, decimal, share, written};

/// The kinds of transaction that move copies between lots at their cost, rather than buying
/// or selling them. A transaction written before transactions named their kind was the
/// scanner's, which only moves copies, so one with no kind is read as a move too.
const MOVES: [&str; 4] = ["split", "merge", "adjust", "transfer"];

fn problem(code: Code, path: &str, params: &[(&str, Value)]) -> Problem {
    Problem::new(code, path, params)
}

/// An amount of money read from a line: its millionths and its currency, when the line
/// states both and they can be read.
fn money(amount: Option<&String>, currency_code: Option<&String>) -> Option<(i128, String)> {
    let amount = decimal(amount?, PLACES)?;
    let code = currency_code.filter(|code| currency(code))?;
    Some((amount, code.clone()))
}

/// The problems with one pair of an amount and its currency.
fn check_money(
    path: &str,
    amount: Option<&String>,
    code: Option<&String>,
    problems: &mut Vec<Problem>,
) {
    let value = |text: Option<&String>| text.cloned().unwrap_or_default().into();
    if amount.is_some_and(|amount| decimal(amount, PLACES).is_none())
        || (amount.is_none() && code.is_some())
    {
        problems.push(problem(
            Code::LedgerAmountInvalid,
            path,
            &[("value", value(amount))],
        ));
    }
    if code.is_some_and(|code| !currency(code)) || (code.is_none() && amount.is_some()) {
        problems.push(problem(
            Code::LedgerCurrencyInvalid,
            path,
            &[("value", value(code))],
        ));
    }
}

fn check_day(path: &str, day: Option<&String>, problems: &mut Vec<Problem>) {
    if let Some(day) = day.filter(|day| Day::read(day).is_none()) {
        problems.push(problem(
            Code::LedgerDateInvalid,
            path,
            &[("value", day.as_str().into())],
        ));
    }
}

fn check_entry(path: &str, entry: &LedgerEntry, problems: &mut Vec<Problem>) {
    let quantity = entry.qty.filter(|quantity| *quantity != 0);
    let named = if entry.holding_id.is_some() {
        quantity.is_some()
    } else {
        entry.qty.is_none() && entry.account_id.is_some()
    };
    let amount = entry
        .amount
        .as_deref()
        .and_then(|amount| decimal(amount, PLACES));
    // A line that adds copies states what they cost, and one that takes them what was got.
    let against = matches!((quantity, amount), (Some(quantity), Some(amount)) if amount.signum() * i128::from(quantity.signum()) < 0);
    if !named || against {
        problems.push(problem(Code::LedgerEntryInvalid, path, &[]));
    }
    check_money(
        path,
        entry.amount.as_ref(),
        entry.currency.as_ref(),
        problems,
    );
    check_money(
        path,
        entry.basis_home.as_ref(),
        entry.home_currency.as_ref(),
        problems,
    );
    if let Some(rate) = entry
        .rate
        .as_ref()
        .filter(|rate| decimal(rate, RATE_PLACES).is_none())
    {
        problems.push(problem(
            Code::LedgerAmountInvalid,
            path,
            &[("value", rate.as_str().into())],
        ));
    }
    check_day(path, entry.rate_date.as_ref(), problems);
    check_day(path, entry.acquired_on.as_ref(), problems);
}

/// The problems with a ledger transaction, each with a path into it; none when it is well
/// formed and balances.
///
/// The day is a day. Each line names a lot and a whole quantity other than zero, or names
/// only an account. Money is a decimal with at most six places beside a currency's code, and a
/// line that adds copies states a cost of zero or more, one that takes them an amount of
/// zero or less. Either every line states money or none does, and money stated sums to
/// zero in each currency.
pub fn check(transaction: &LedgerTransaction) -> Vec<Problem> {
    let mut problems = Vec::new();
    if Day::read(&transaction.date).is_none() {
        let value = [("value", transaction.date.as_str().into())];
        problems.push(problem(Code::LedgerDateInvalid, "/date", &value));
    }
    if transaction.entries.is_empty() {
        problems.push(problem(Code::LedgerEntryInvalid, "/entries", &[]));
    }
    for (at, entry) in transaction.entries.iter().enumerate() {
        check_entry(&format!("/entries/{at}"), entry, &mut problems);
    }
    let stated = (transaction.entries.iter())
        .filter(|entry| entry.amount.is_some())
        .count();
    if stated > 0 && stated < transaction.entries.len() {
        problems.push(problem(Code::LedgerMoneyPartial, "/entries", &[]));
    }
    if problems.is_empty() && stated > 0 {
        let mut sums: BTreeMap<String, i128> = BTreeMap::new();
        for entry in &transaction.entries {
            if let Some((amount, code)) = money(entry.amount.as_ref(), entry.currency.as_ref()) {
                *sums.entry(code).or_default() += amount;
            }
        }
        for (code, sum) in sums.into_iter().filter(|(_, sum)| *sum != 0) {
            let params = [("currency", code.into()), ("sum", written(sum).into())];
            problems.push(problem(Code::LedgerUnbalanced, "/entries", &params));
        }
    }
    problems
}

/// Copies of one acquisition in a lot: how many, what they cost, and when they came.
#[derive(Clone, Debug)]
struct Layer {
    acquired_in: Option<String>,
    acquired_on: Option<Day>,
    quantity: i64,
    cost: Option<(i128, String)>,
    home: Option<(i128, String)>,
}

impl Layer {
    /// Take `part` of the layer's copies, with their share of its cost.
    fn split_off(&mut self, part: i64) -> Self {
        let take = |figure: &mut Option<(i128, String)>, whole: i64| {
            figure.as_mut().map(|(amount, code)| {
                let taken = share(*amount, part, whole);
                *amount -= taken;
                (taken, code.clone())
            })
        };
        let whole = self.quantity;
        let piece = Self {
            acquired_in: self.acquired_in.clone(),
            acquired_on: self.acquired_on,
            quantity: part,
            cost: take(&mut self.cost, whole),
            home: take(&mut self.home, whole),
        };
        self.quantity -= part;
        piece
    }
}

/// The layers of every lot, each lot's oldest first.
#[derive(Default)]
struct Book {
    lots: HashMap<String, Vec<Layer>>,
}

impl Book {
    /// Add a layer to a lot, after every layer acquired on the same day or before.
    fn add(&mut self, holding: &str, layer: Layer) {
        let layers = self.lots.entry(holding.to_owned()).or_default();
        let at = layers.partition_point(|held| held.acquired_on <= layer.acquired_on);
        layers.insert(at, layer);
    }

    /// Take copies from a lot: from the acquisition named first, then the oldest. Copies
    /// past what the lot holds come as one layer of nothing known, and how many is given.
    fn take(&mut self, holding: &str, copies: i64, named: Option<&str>) -> (Vec<Layer>, i64) {
        let layers = self.lots.entry(holding.to_owned()).or_default();
        let (mut taken, mut wanted) = (Vec::new(), copies);
        while wanted > 0 && !layers.is_empty() {
            let at = (layers.iter())
                .position(|layer| named.is_some() && layer.acquired_in.as_deref() == named)
                .unwrap_or(0);
            let part = wanted.min(layers[at].quantity);
            taken.push(layers[at].split_off(part));
            if layers[at].quantity == 0 {
                layers.remove(at);
            }
            wanted -= part;
        }
        if wanted > 0 {
            taken.push(Layer {
                acquired_in: None,
                acquired_on: None,
                quantity: wanted,
                cost: None,
                home: None,
            });
        }
        (taken, wanted)
    }
}

/// Take `part` copies from the front of what a move took, splitting a layer where needed.
fn pour(taken: &mut Vec<Layer>, mut part: i64) -> (Vec<Layer>, i64) {
    let mut poured = Vec::new();
    while part > 0 && !taken.is_empty() {
        let copies = part.min(taken[0].quantity);
        poured.push(taken[0].split_off(copies));
        if taken[0].quantity == 0 {
            taken.remove(0);
        }
        part -= copies;
    }
    (poured, part)
}

/// A transaction read for the replay: its place among those given, its id, and its day.
struct Read {
    place: usize,
    id: String,
    day: Day,
    transaction: LedgerTransaction,
}

/// A layer a line adds: its copies acquired by the transaction, at the line's cost.
fn acquired(read: &Read, entry: &LedgerEntry, quantity: i64) -> Layer {
    let acquired_on = entry.acquired_on.as_deref().and_then(Day::read);
    Layer {
        acquired_in: Some(read.id.clone()),
        acquired_on: Some(acquired_on.unwrap_or(read.day)),
        quantity,
        cost: money(entry.amount.as_ref(), entry.currency.as_ref()),
        home: money(entry.basis_home.as_ref(), entry.home_currency.as_ref()),
    }
}

/// Copies taken by a sale or a trade: one line for each layer, with its share of what was
/// got for the line's copies.
fn disposed(
    read: &Read,
    holding: &str,
    entry: &LedgerEntry,
    taken: Vec<Layer>,
    lots: &mut Vec<LotGain>,
) {
    let negated = |figure: Option<(i128, String)>| figure.map(|(amount, code)| (-amount, code));
    let mut proceeds = negated(money(entry.amount.as_ref(), entry.currency.as_ref()));
    let mut home = negated(money(
        entry.basis_home.as_ref(),
        entry.home_currency.as_ref(),
    ));
    let mut left: i64 = taken.iter().map(|layer| layer.quantity).sum();
    for layer in taken {
        let part = |figure: &mut Option<(i128, String)>| {
            figure.as_mut().map(|(amount, code)| {
                let got = share(*amount, layer.quantity, left);
                *amount -= got;
                (got, code.clone())
            })
        };
        let (got, got_home) = (part(&mut proceeds), part(&mut home));
        left -= layer.quantity;
        let in_home =
            matches!((&layer.home, &got_home), (Some((_, held)), Some((_, sold))) if held == sold);
        let (cost, got) = if in_home {
            (layer.home, got_home)
        } else {
            (layer.cost, got)
        };
        let gain = match (&cost, &got) {
            (Some((paid, held)), Some((sold, code))) if held == code => {
                Some((sold - paid, code.clone()))
            }
            _ => None,
        };
        let shown = |figure: Option<(i128, String)>| {
            figure.map(|(amount, currency)| Money {
                amount: written(amount),
                currency,
            })
        };
        lots.push(LotGain {
            transaction_id: read.id.clone(),
            holding_id: holding.to_owned(),
            holding: None,
            acquired_in: layer.acquired_in,
            acquired_on: layer.acquired_on.map(|day| day.to_string()),
            disposed_on: read.day.to_string(),
            quantity: u32::try_from(layer.quantity).unwrap_or(u32::MAX),
            cost: shown(cost),
            proceeds: shown(got),
            gain: shown(gain),
            long_term: layer.acquired_on.map(|day| read.day > day.a_year_later()),
        });
    }
}

/// Replay one transaction against the book.
fn replay(read: &Read, book: &mut Book, lots: &mut Vec<LotGain>, problems: &mut Vec<Problem>) {
    let kind = read.transaction.kind.as_deref();
    let moves = kind.is_none_or(|kind| MOVES.contains(&kind));
    let mut moved = Vec::new();
    for entry in &read.transaction.entries {
        if let (Some(holding), Some(quantity)) = (
            &entry.holding_id,
            entry.qty.filter(|quantity| *quantity < 0),
        ) {
            let (taken, short) = book.take(holding, -quantity, entry.acquired_in.as_deref());
            if short > 0 {
                let params = [
                    ("holding_id", holding.as_str().into()),
                    ("short", short.into()),
                ];
                let path = format!("/transactions/{}", read.place);
                problems.push(problem(Code::LedgerLotShort, &path, &params));
            }
            if moves {
                moved.extend(taken);
            } else {
                disposed(read, holding, entry, taken, lots);
            }
        }
    }
    for entry in &read.transaction.entries {
        if let (Some(holding), Some(quantity)) = (
            &entry.holding_id,
            entry.qty.filter(|quantity| *quantity > 0),
        ) {
            let (poured, new) = if moves {
                pour(&mut moved, quantity)
            } else {
                (Vec::new(), quantity)
            };
            for layer in poured {
                book.add(holding, layer);
            }
            if new > 0 {
                book.add(holding, acquired(read, entry, new));
            }
        }
    }
}

/// The instant a transaction was recorded at, when it says and it can be read. Those that do
/// not say come first in their day.
fn recorded(transaction: &LedgerTransaction) -> Option<OffsetDateTime> {
    let text = transaction.recorded_at.as_deref()?;
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

/// The year, currency, and holding period a line's gain counts toward.
type Period = (i32, String, Option<bool>);

/// The gains and losses of a ledger's transactions: one line for the copies of each
/// acquisition each transaction took, in the order they were taken, and the totals of each
/// year and currency, over the copies held a year or less, those held longer, and apart
/// from both any whose day of purchase is unknown, so that no total claims a period its
/// lines do not.
///
/// The transactions are the rows of `ledger_transactions`, in any order. They are replayed
/// by day, within a day by when they were recorded, and then by id, so that copies an
/// import added are there for a sale recorded after it the same day, whatever their ids. A row that cannot be read, or whose transaction is not well formed, is left out
/// with its problems, each with a path that starts with its place among those given.
pub fn gains(transactions: &[Record]) -> Gains {
    let mut problems = Vec::new();
    let mut readable = Vec::new();
    for (place, row) in transactions.iter().enumerate() {
        let path = format!("/transactions/{place}");
        match from_json::<LedgerTransaction>(&row.record) {
            Ok(transaction) => {
                let found = check(&transaction);
                if found.is_empty() {
                    let day =
                        Day::read(&transaction.date).expect("a checked transaction has a day");
                    readable.push(Read {
                        place,
                        id: row.id.clone(),
                        day,
                        transaction,
                    });
                }
                problems.extend(found.into_iter().map(|found| Problem {
                    path: format!("{path}{}", found.path),
                    ..found
                }));
            }
            Err(_) => {
                let params = [("entity", "ledger_transactions".into())];
                problems.push(problem(Code::SyncInvalidFields, &path, &params));
            }
        }
    }
    readable.sort_by_cached_key(|read| (read.day, recorded(&read.transaction), read.id.clone()));
    let (mut book, mut lots) = (Book::default(), Vec::new());
    for read in &readable {
        replay(read, &mut book, &mut lots, &mut problems);
    }
    let mut totals: BTreeMap<Period, (u32, i128, i128, i128)> = BTreeMap::new();
    for lot in &lots {
        if let (Some(cost), Some(proceeds), Some(gain)) = (&lot.cost, &lot.proceeds, &lot.gain) {
            let year = Day::read(&lot.disposed_on).map_or(0, |day| day.year);
            let period = (year, gain.currency.clone(), lot.long_term);
            let total = totals.entry(period).or_default();
            let read = |money: &Money| decimal(&money.amount, PLACES).unwrap_or_default();
            total.0 += lot.quantity;
            total.1 += read(proceeds);
            total.2 += read(cost);
            total.3 += read(gain);
        }
    }
    let totals = totals
        .into_iter()
        .map(
            |((year, currency, long_term), (quantity, proceeds, cost, gain))| GainTotal {
                year,
                currency,
                long_term,
                quantity,
                proceeds: written(proceeds),
                cost: written(cost),
                gain: written(gain),
            },
        )
        .collect();
    Gains {
        stamp: Stamp::default(),
        lots,
        totals,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::{Value as Json, json};

    use super::*;

    fn transaction(value: Json) -> LedgerTransaction {
        serde_json::from_value(value).unwrap()
    }

    fn codes(value: Json) -> Vec<String> {
        check(&transaction(value))
            .into_iter()
            .map(|problem| problem.code)
            .collect()
    }

    #[test]
    fn a_balanced_purchase_and_a_move_with_no_money_are_well_formed() {
        let bought = json!({"date": "2026-03-01", "entries": [
            {"holding_id": "a", "qty": 4, "amount": "12", "currency": "USD"},
            {"account_id": "cash", "amount": "-12", "currency": "USD"}]});
        assert!(codes(bought).is_empty());
        let scanned = json!({"date": "2026-03-01", "recorded_at": "2026-03-01T10:00:00.000-05:00", "entries": [{"holding_id": "a", "qty": 1}]});
        assert!(codes(scanned).is_empty());
    }

    #[test]
    fn money_must_be_exact_stated_on_every_line_or_none_and_balance() {
        let partial = json!({"date": "2026-03-01", "entries": [
            {"holding_id": "a", "qty": 1, "amount": "2", "currency": "USD"}, {"account_id": "cash"}]});
        assert_eq!(codes(partial), ["ledger.money_partial"]);
        let unbalanced = json!({"date": "2026-03-01", "entries": [
            {"holding_id": "a", "qty": 1, "amount": "2", "currency": "USD"},
            {"account_id": "cash", "amount": "-1.5", "currency": "USD"}]});
        let found = check(&transaction(unbalanced));
        assert_eq!(found[0].code, "ledger.unbalanced");
        assert_eq!(found[0].params["sum"], Value::from("0.5"));
        let unread = json!({"date": "2026-02-30", "entries": [
            {"holding_id": "a", "qty": 1, "amount": "2.0000001", "currency": "usd"},
            {"account_id": "cash", "amount": "-2", "currency": "USD"}]});
        assert_eq!(
            codes(unread),
            [
                "ledger.date_invalid",
                "ledger.amount_invalid",
                "ledger.currency_invalid"
            ]
        );
    }

    #[test]
    fn a_line_names_a_lot_or_an_account_and_its_money_follows_its_copies() {
        let lines = [
            json!({"holding_id": "a", "qty": 0}),
            json!({"holding_id": "a"}),
            json!({"account_id": "cash", "qty": 1}),
            json!({"qty": 1}),
            json!({}),
        ];
        for line in lines {
            let value = json!({"date": "2026-03-01", "entries": [line]});
            assert_eq!(codes(value), ["ledger.entry_invalid"]);
        }
        let negative_cost = json!({"date": "2026-03-01", "entries": [
            {"holding_id": "a", "qty": 1, "amount": "-2", "currency": "USD"},
            {"account_id": "cash", "amount": "2", "currency": "USD"}]});
        assert_eq!(codes(negative_cost), ["ledger.entry_invalid"]);
    }

    fn row(id: &str, value: Json) -> Record {
        Record {
            id: id.to_owned(),
            version: 1,
            record: value.to_string(),
            quantity: None,
            current: None,
            pending: false,
        }
    }

    fn figure(money: Option<&Money>) -> Option<String> {
        money.map(|money| format!("{} {}", money.amount, money.currency))
    }

    #[test]
    fn a_sale_takes_the_oldest_copies_first_and_shares_its_proceeds_exactly() {
        let ledger = [
            row(
                "t3",
                json!({"kind": "dispose", "date": "2026-02-01", "entries": [
                {"holding_id": "a", "qty": -3, "amount": "-10", "currency": "USD"},
                {"account_id": "cash", "amount": "10", "currency": "USD"}]}),
            ),
            row(
                "t1",
                json!({"kind": "acquire", "date": "2024-01-10", "entries": [
                {"holding_id": "a", "qty": 2, "amount": "3", "currency": "USD"},
                {"account_id": "cash", "amount": "-3", "currency": "USD"}]}),
            ),
            row(
                "t2",
                json!({"kind": "acquire", "date": "2025-06-01", "entries": [
                {"holding_id": "a", "qty": 3, "amount": "10", "currency": "USD"},
                {"account_id": "cash", "amount": "-10", "currency": "USD"}]}),
            ),
        ];
        let gains = gains(&ledger);
        assert!(gains.problems.is_empty());
        let lines: Vec<_> = (gains.lots.iter())
            .map(|lot| {
                (
                    lot.acquired_in.as_deref(),
                    lot.quantity,
                    figure(lot.cost.as_ref()),
                    figure(lot.proceeds.as_ref()),
                    figure(lot.gain.as_ref()),
                    lot.long_term,
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                (
                    Some("t1"),
                    2,
                    Some("3 USD".into()),
                    Some("6.666667 USD".into()),
                    Some("3.666667 USD".into()),
                    Some(true)
                ),
                (
                    Some("t2"),
                    1,
                    Some("3.333333 USD".into()),
                    Some("3.333333 USD".into()),
                    Some("0 USD".into()),
                    Some(false)
                ),
            ]
        );
        let totals: Vec<_> = (gains.totals.iter())
            .map(|total| {
                (
                    total.year,
                    total.long_term,
                    total.quantity,
                    total.gain.as_str(),
                )
            })
            .collect();
        assert_eq!(
            totals,
            [
                (2026, Some(false), 1, "0"),
                (2026, Some(true), 2, "3.666667")
            ]
        );
    }

    #[test]
    fn a_named_acquisition_goes_first_and_a_split_keeps_the_cost() {
        let ledger = [
            row(
                "t1",
                json!({"kind": "acquire", "date": "2025-01-01", "entries": [
                {"holding_id": "a", "qty": 1, "amount": "1", "currency": "EUR"},
                {"account_id": "cash", "amount": "-1", "currency": "EUR"}]}),
            ),
            row(
                "t2",
                json!({"kind": "acquire", "date": "2025-02-01", "entries": [
                {"holding_id": "a", "qty": 1, "amount": "5", "currency": "EUR"},
                {"account_id": "cash", "amount": "-5", "currency": "EUR"}]}),
            ),
            row(
                "t3",
                json!({"kind": "split", "date": "2025-03-01", "entries": [
                {"holding_id": "a", "qty": -2}, {"holding_id": "b", "qty": 2}]}),
            ),
            row(
                "t4",
                json!({"kind": "dispose", "date": "2025-04-01", "entries": [
                {"holding_id": "b", "qty": -1, "acquired_in": "t2", "amount": "-4", "currency": "EUR"},
                {"account_id": "cash", "amount": "4", "currency": "EUR"}]}),
            ),
        ];
        let gains = gains(&ledger);
        assert_eq!(gains.lots.len(), 1);
        assert_eq!(gains.lots[0].acquired_in.as_deref(), Some("t2"));
        assert_eq!(
            figure(gains.lots[0].gain.as_ref()).as_deref(),
            Some("-1 EUR")
        );
    }

    #[test]
    fn copies_of_unknown_cost_are_unknown_and_never_zero() {
        let ledger = [
            row(
                "t1",
                json!({"date": "2025-01-01", "entries": [{"holding_id": "a", "qty": 1}]}),
            ),
            row(
                "t2",
                json!({"kind": "dispose", "date": "2025-04-01", "entries": [
                {"holding_id": "a", "qty": -2, "amount": "-4", "currency": "USD"},
                {"account_id": "cash", "amount": "4", "currency": "USD"}]}),
            ),
        ];
        let gains = gains(&ledger);
        assert_eq!(gains.lots.len(), 2);
        assert!(
            gains
                .lots
                .iter()
                .all(|lot| lot.cost.is_none() && lot.gain.is_none())
        );
        assert_eq!(
            figure(gains.lots[0].proceeds.as_ref()).as_deref(),
            Some("2 USD")
        );
        assert!(gains.totals.is_empty());
        assert_eq!(gains.problems[0].code, "ledger.lot_short");
    }

    #[test]
    fn a_day_is_replayed_in_the_order_its_transactions_were_recorded() {
        // An import's id is made from its file, so it may sort after a sale recorded later
        // that day; the sale still takes the copies the import added, even across offsets.
        let ledger = [
            row(
                "0192f3a0-0000-7000-8000-000000000001",
                json!({"kind": "dispose", "date": "2026-03-01", "recorded_at": "2026-03-01T11:00:00.000-05:00", "entries": [
                {"holding_id": "a", "qty": -1, "amount": "-5", "currency": "USD"},
                {"account_id": "cash", "amount": "5", "currency": "USD"}]}),
            ),
            row(
                "f3a0e000-0000-8000-8000-000000000001",
                json!({"kind": "acquire", "date": "2026-03-01", "recorded_at": "2026-03-01T15:30:00.000Z", "entries": [
                {"holding_id": "a", "qty": 1, "amount": "2", "currency": "USD"},
                {"account_id": "cash", "amount": "-2", "currency": "USD"}]}),
            ),
        ];
        let gains = gains(&ledger);
        assert!(gains.problems.is_empty(), "{:?}", gains.problems);
        assert_eq!(
            figure(gains.lots[0].gain.as_ref()).as_deref(),
            Some("3 USD")
        );
    }

    #[test]
    fn a_sale_in_another_currency_gains_in_the_home_currency() {
        let ledger = [
            row(
                "t1",
                json!({"kind": "acquire", "date": "2025-01-01", "entries": [
                {"holding_id": "a", "qty": 1, "amount": "10", "currency": "EUR", "basis_home": "11", "home_currency": "USD", "rate": "1.1", "rate_source": "ecb", "rate_date": "2025-01-01"},
                {"account_id": "cash", "amount": "-10", "currency": "EUR"}]}),
            ),
            row(
                "t2",
                json!({"kind": "dispose", "date": "2025-02-01", "entries": [
                {"holding_id": "a", "qty": -1, "amount": "-15", "currency": "USD", "basis_home": "-15", "home_currency": "USD"},
                {"account_id": "cash", "amount": "15", "currency": "USD"}]}),
            ),
        ];
        let gains = gains(&ledger);
        assert_eq!(
            figure(gains.lots[0].gain.as_ref()).as_deref(),
            Some("4 USD")
        );
        assert_eq!(gains.totals[0].gain, "4");
    }

    proptest! {
        /// Whatever copies are bought, at whatever costs, and however they are sold off in
        /// parts, the costs of the copies sold sum to what was paid for them, to the
        /// millionth, and so do the proceeds to what was got.
        #[test]
        fn selling_everything_accounts_for_every_millionth(
            bought in proptest::collection::vec((1_i64..20, 0_i64..10_000_000), 1..6),
            parts in proptest::collection::vec(1_i64..7, 1..8),
            got in 0_i64..50_000_000,
        ) {
            let line = |qty: i64, amount: i64| json!({"holding_id": "a", "qty": qty, "amount": written(i128::from(amount)), "currency": "USD"});
            let cash = |amount: i64| json!({"account_id": "cash", "amount": written(i128::from(amount)), "currency": "USD"});
            let mut ledger = Vec::new();
            for (at, (copies, paid)) in bought.iter().enumerate() {
                let entries = json!([line(*copies, *paid), cash(-paid)]);
                ledger.push(row(&format!("a{at}"), json!({"kind": "acquire", "date": "2025-01-01", "entries": entries})));
            }
            let held: i64 = bought.iter().map(|(copies, _)| copies).sum();
            let mut left = held;
            for (at, part) in parts.iter().chain([&held]).enumerate() {
                let sold = (*part).min(left);
                if sold > 0 {
                    let entries = json!([line(-sold, -got), cash(got)]);
                    ledger.push(row(&format!("s{at}"), json!({"kind": "dispose", "date": "2026-01-01", "entries": entries})));
                    left -= sold;
                }
            }
            let gains = gains(&ledger);
            prop_assert!(gains.problems.is_empty());
            let sum = |figure: fn(&LotGain) -> Option<&Money>| -> i128 {
                gains.lots.iter().map(|lot| decimal(&figure(lot).unwrap().amount, PLACES).unwrap()).sum()
            };
            let sales = i128::try_from(ledger.len() - bought.len()).unwrap();
            prop_assert_eq!(sum(|lot| lot.cost.as_ref()), bought.iter().map(|(_, paid)| i128::from(*paid)).sum::<i128>());
            prop_assert_eq!(sum(|lot| lot.proceeds.as_ref()), sales * i128::from(got));
        }
    }
}
