//! The lots and scans in the local database, and the ledger transactions that move copies
//! between them, count them in and out with the money paid or got, and name what a gain
//! was made on.
//!
//! A lot outlives its copies. The ledger names lots by their ids, and sync moves the lot a
//! transaction opens out of the transaction's row into a row of its own, so the lot's row is
//! the one place that says what its copies were. A lot left with no copies is kept, with
//! none, and copies of its holding that come back join it again.

use std::collections::BTreeMap;

use riffle_core_api::{
    Code, Decision, Gains, Holding, LedgerEntry, LedgerTransaction, Lot, Money, NewScan, Operation,
    Problem, ScanRecord, to_json,
};
use riffle_core_math::ledger::gains;
use riffle_core_math::money::{PLACES, decimal, written};
use riffle_core_store::{Result, Store};
use riffle_core_sync as sync;
use riffle_core_sync::kinds::{CREATE, HOLDINGS, LEDGER, SET_FIELDS};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::failed;
use crate::moment::Time;

/// The scans, one row for each card shown to the scanner.
const SCANS: &str = "scans";

/// The method recorded for a card typed with no recognition index loaded.
pub const MANUAL: &str = "manual";

/// The account the money for copies bought comes from, and the money for copies sold goes
/// to: the person's own.
pub(crate) const CASH: &str = "cash";

/// The lots that hold a copy, and every scan.
pub(crate) type Read = (Vec<Lot>, Vec<ScanRecord>);

/// A scan's row: what the scanner decided, and the lot its copy is in now, if any.
#[derive(Serialize, Deserialize)]
struct ScanRow {
    scanned_at: String,
    decision: Decision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offered: Option<Holding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    score: Option<f64>,
    method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lot_id: Option<String>,
}

/// A lot's row: what its copies share, and its times. Its quantity is the ledger's. The id
/// is given only where a transaction opens the lot.
#[derive(Serialize, Deserialize)]
pub(crate) struct LotRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub holding: Holding,
    first_saved: String,
    last_changed: String,
}

/// A ledger transaction as this crate writes it: the transaction, and the lots it opens.
#[derive(Serialize, Deserialize)]
pub(crate) struct Transaction {
    #[serde(flatten)]
    pub ledger: LedgerTransaction,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holdings: Vec<LotRow>,
}

impl Transaction {
    /// A transaction at a moment that adds copies to and takes them from lots, with no
    /// money stated, and opens the lots given.
    pub fn new(
        lots: impl IntoIterator<Item = (String, i64)>,
        opened: Vec<LotRow>,
        at: &Time,
    ) -> Self {
        let line = |(holding_id, qty)| LedgerEntry {
            holding_id: Some(holding_id),
            qty: Some(qty),
            ..LedgerEntry::default()
        };
        Self {
            ledger: LedgerTransaction {
                date: at.day(),
                recorded_at: Some(at.text.clone()),
                entries: lots.into_iter().map(line).collect(),
                ..LedgerTransaction::default()
            },
            holdings: opened,
        }
    }
}

/// A row as this crate reads it: its id, its quantity when it is a lot, and its fields.
pub(crate) struct Row<T> {
    pub id: String,
    pub quantity: i64,
    pub fields: T,
}

/// An entity's rows, by their ids: oldest first where they are version 7 UUIDs, which sort
/// by time.
pub(crate) fn rows<T: DeserializeOwned>(store: &mut Store, entity: &str) -> Result<Vec<Row<T>>> {
    let read = sync::rows(store, entity);
    failed(read.problems)?;
    let mut rows = read
        .rows
        .into_iter()
        .map(|row| match serde_json::from_str(&row.record) {
            Ok(fields) => Ok(Row {
                quantity: row.quantity.unwrap_or(0),
                id: row.id,
                fields,
            }),
            Err(_) => {
                let params = [("entity", entity.into()), ("row_id", row.id.into())];
                Err(Problem::new(Code::ScanRowUnreadable, "", &params))
            }
        })
        .collect::<Result<Vec<_>>>()?;
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(rows)
}

/// The lots that hold a copy, oldest first.
pub(crate) fn held_lots(store: &mut Store) -> Result<Vec<Row<LotRow>>> {
    let mut lots = rows::<LotRow>(store, HOLDINGS)?;
    lots.retain(|lot| lot.quantity > 0);
    Ok(lots)
}

/// The lots copies may join or leave, oldest first: every lot kept, emptied or not, but those
/// a split or a merge used up.
pub(crate) fn open_lots(store: &mut Store) -> Result<Vec<Row<LotRow>>> {
    let mut lots = rows::<LotRow>(store, HOLDINGS)?;
    let used_up = store.transaction(|tables| {
        let lots = lots.iter().map(|lot| tables.consumed_by(&lot.id));
        lots.map(|consumed| consumed.map(|by| by.is_some()))
            .collect::<Result<Vec<bool>>>()
    })?;
    let mut used_up = used_up.into_iter();
    lots.retain(|_| !used_up.next().unwrap_or_default());
    Ok(lots)
}

pub(crate) fn operation(
    entity: &str,
    row_id: &str,
    operation: &str,
    fields: &impl Serialize,
) -> Operation {
    Operation {
        entity: entity.to_owned(),
        row_id: Some(row_id.to_owned()),
        operation: operation.to_owned(),
        fields: to_json(fields),
    }
}

/// Apply changes in one transaction: all of them, or none.
pub(crate) fn apply(store: &mut Store, changes: &[Operation]) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    failed(sync::apply_all(store, changes).problems)
}

/// Whether a copy is saved as something other than what the scanner offered: another
/// printing or finish, or anything when it offered nothing. A condition is the person's to
/// set, so a change of condition alone is no correction.
fn corrected(offered: Option<&Holding>, saved: Option<&Holding>) -> bool {
    saved.is_some_and(|saved| {
        offered.is_none_or(|offered| {
            !saved.printing.is_same(&offered.printing) || saved.finish != offered.finish
        })
    })
}

/// The lots that hold a copy, each with the newest scan in it, and every scan with what it
/// is saved as now.
pub(crate) fn read(store: &mut Store) -> Result<Read> {
    let scans = rows::<ScanRow>(store, SCANS)?;
    let newest = |lot: &str| {
        let named = scans.iter().rev();
        named
            .filter(|scan| scan.fields.lot_id.as_deref() == Some(lot))
            .map(|scan| scan.id.clone())
            .next()
    };
    let lots: Vec<Lot> = held_lots(store)?
        .into_iter()
        .map(|row| Lot {
            newest_scan: newest(&row.id),
            quantity: u32::try_from(row.quantity).unwrap_or(u32::MAX),
            id: row.id,
            holding: row.fields.holding,
            first_saved: row.fields.first_saved,
            last_changed: row.fields.last_changed,
        })
        .collect();
    let holdings: BTreeMap<&str, &Holding> = lots
        .iter()
        .map(|lot| (lot.id.as_str(), &lot.holding))
        .collect();
    let scans = scans
        .into_iter()
        .map(|row| {
            let saved = row
                .fields
                .lot_id
                .as_deref()
                .and_then(|lot| holdings.get(lot));
            let saved = saved.map(|holding| (*holding).clone());
            ScanRecord {
                corrected: corrected(row.fields.offered.as_ref(), saved.as_ref()),
                id: row.id,
                scanned_at: row.fields.scanned_at,
                decision: row.fields.decision,
                offered: row.fields.offered,
                score: row.fields.score,
                method: row.fields.method,
                saved,
                lot_id: row.fields.lot_id,
            }
        })
        .collect();
    Ok((lots, scans))
}

/// Record what the scanner decided about one card, and save the copy of a card it accepted.
pub(crate) fn record(store: &mut Store, scan: &NewScan, at: &Time) -> Result<String> {
    let accepted = scan.decision == Decision::Accepted;
    if accepted && scan.offered.is_none() {
        return Err(Problem::new(Code::ScanAcceptedWithoutPrinting, "", &[]));
    }
    let id = at.new_id()?;
    let row = ScanRow {
        scanned_at: at.text.clone(),
        decision: scan.decision,
        offered: scan.offered.clone(),
        score: scan.score,
        method: scan.method.clone().unwrap_or_else(|| MANUAL.to_owned()),
        lot_id: None,
    };
    let saved = scan.offered.as_ref().filter(|_| accepted);
    let mut changes = vec![operation(SCANS, &id, CREATE, &row)];
    changes.extend(moves(store, &id, None, saved, at)?);
    apply(store, &changes)?;
    Ok(id)
}

/// Move a scan's copy to the lot for a holding, or with none out of every lot, in one
/// transaction.
pub(crate) fn place(
    store: &mut Store,
    scan_id: &str,
    holding: Option<&Holding>,
    at: &Time,
) -> Result<String> {
    let scans = rows::<ScanRow>(store, SCANS)?;
    let Some(scan) = scans.iter().find(|scan| scan.id == scan_id) else {
        let params = [("scan_id", scan_id.into())];
        return Err(Problem::new(Code::ScanUnknownScan, "", &params));
    };
    let changes = moves(store, scan_id, scan.fields.lot_id.as_deref(), holding, at)?;
    apply(store, &changes)?;
    Ok(scan_id.to_owned())
}

/// The changes that move a scan's copy from one lot to the lot for a holding: a ledger
/// transaction that names the scan, the scan's new lot, and the lots it leaves and joins.
/// Every lot touched but one it opens gets a new change time. A copy already in the lot for
/// the holding needs no change.
fn moves(
    store: &mut Store,
    scan: &str,
    from: Option<&str>,
    holding: Option<&Holding>,
    at: &Time,
) -> Result<Vec<Operation>> {
    let lots = open_lots(store)?;
    let (to, opened) = match holding {
        Some(holding) => {
            let (lot, opened) = lot_for(&lots, holding, || at.new_id(), at)?;
            (Some(lot), opened)
        }
        None => (None, None),
    };
    if from == to.as_deref() {
        return Ok(Vec::new());
    }
    let joins_an_open_lot = opened.is_none();
    let lines =
        (from.map(|lot| (lot.to_owned(), -1)).into_iter()).chain(to.clone().map(|lot| (lot, 1)));
    let mut transaction = Transaction::new(lines, opened.into_iter().collect(), at);
    transaction.ledger.scan_id = Some(scan.to_owned());
    let kind = if from.is_none() { "acquire" } else { "adjust" };
    let mut changes = vec![
        operation(LEDGER, &at.new_id()?, kind, &transaction),
        operation(SCANS, scan, SET_FIELDS, &json!({"lot_id": to})),
    ];
    changes.extend(from.map(|lot| touched(lot, at)));
    if let Some(to) = to.filter(|_| joins_an_open_lot) {
        changes.push(touched(&to, at));
    }
    Ok(changes)
}

/// The lot copies of a holding join: the lot of those given that holds a copy of it, or else
/// one that held copies of it once, or else a new lot, with the id made for it, which is
/// given back to be opened.
pub(crate) fn lot_for(
    lots: &[Row<LotRow>],
    holding: &Holding,
    new_id: impl FnOnce() -> Result<String>,
    at: &Time,
) -> Result<(String, Option<LotRow>)> {
    let of_holding = || {
        lots.iter()
            .filter(|lot| lot.fields.holding.is_same(holding))
    };
    if let Some(lot) = (of_holding().find(|lot| lot.quantity > 0)).or_else(|| of_holding().next()) {
        return Ok((lot.id.clone(), None));
    }
    let id = new_id()?;
    let lot = LotRow {
        id: Some(id.clone()),
        holding: holding.clone(),
        first_saved: at.text.clone(),
        last_changed: at.text.clone(),
    };
    Ok((id, Some(lot)))
}

/// The change that gives a lot a copy joined or left at a moment.
pub(crate) fn touched(lot: &str, at: &Time) -> Operation {
    operation(HOLDINGS, lot, SET_FIELDS, &json!({"last_changed": at.text}))
}

/// Finish a move a crash cut short, at a moment.
///
/// A move is one transaction now, so this crate never leaves one half-written. A database
/// written before that, by the iPhone app's own store, may hold one, and this puts it
/// right. Such a move wrote its ledger transaction before the scan's row, and the
/// transaction names the scan, so the ledger says where each scan's copy is: in the lot the
/// newest transaction naming it adds to, or in none. A scan whose row says otherwise is put
/// right. An accepted scan the ledger never names is saved, as recording it would have
/// done.
pub(crate) fn repair(store: &mut Store, at: &Time) -> Result<()> {
    let mut placed: BTreeMap<String, Option<String>> = BTreeMap::new();
    for transaction in rows::<Transaction>(store, LEDGER)? {
        let ledger = transaction.fields.ledger;
        if let Some(scan) = &ledger.scan_id {
            let joined = ledger.lots().find(|(_, qty)| *qty > 0);
            placed.insert(scan.clone(), joined.map(|(lot, _)| lot.to_owned()));
        }
    }
    for scan in rows::<ScanRow>(store, SCANS)? {
        match placed.get(&scan.id) {
            Some(lot) if *lot != scan.fields.lot_id => {
                let fields = json!({ "lot_id": lot });
                apply(store, &[operation(SCANS, &scan.id, SET_FIELDS, &fields)])?;
            }
            Some(_) => {}
            None if scan.fields.decision == Decision::Accepted => {
                if let Some(offered) = &scan.fields.offered {
                    place(store, &scan.id, Some(offered), at)?;
                }
            }
            None => {}
        }
    }
    Ok(())
}

/// A lot of those kept, or the problem that there is none by its id.
fn kept_lot(store: &mut Store, lot_id: &str) -> Result<Row<LotRow>> {
    let lots = rows::<LotRow>(store, HOLDINGS)?;
    lots.into_iter()
        .find(|lot| lot.id == lot_id)
        .ok_or_else(|| {
            let params = [("entity", HOLDINGS.into()), ("row_id", lot_id.into())];
            Problem::new(Code::SyncRowMissing, "", &params)
        })
}

/// Add lines of the person's `cash` that pay for the money the transaction's other lines
/// state, so that it sums to zero in each currency.
pub(crate) fn balance(entries: &mut Vec<LedgerEntry>) {
    let mut sums: BTreeMap<String, i128> = BTreeMap::new();
    for entry in entries.iter() {
        let amount = entry
            .amount
            .as_ref()
            .and_then(|amount| decimal(amount, PLACES));
        if let (Some(amount), Some(currency)) = (amount, &entry.currency) {
            *sums.entry(currency.clone()).or_default() += amount;
        }
    }
    entries.extend(sums.into_iter().map(|(currency, amount)| LedgerEntry {
        account_id: Some(CASH.to_owned()),
        amount: Some(written(-amount)),
        currency: Some(currency),
        ..LedgerEntry::default()
    }));
}

/// Add copies to a lot, or take them from it, on a day, as one transaction: an `acquire` of
/// copies added, a `dispose` of copies taken. With money, the lot's line states what the
/// copies cost or what was got for them, and a line of the person's `cash` balances it.
/// Gives the transaction's id.
pub(crate) fn count(
    store: &mut Store,
    lot_id: &str,
    quantity: i64,
    paid: Option<&Money>,
    day: Option<&str>,
    at: &Time,
) -> Result<String> {
    kept_lot(store, lot_id)?;
    let day = day.map_or_else(|| at.day(), str::to_owned);
    let mut transaction = Transaction::new([(lot_id.to_owned(), quantity)], Vec::new(), at);
    transaction.ledger.date.clone_from(&day);
    let mut parts = vec![
        "count".to_owned(),
        lot_id.to_owned(),
        quantity.to_string(),
        day,
    ];
    if let Some(paid) = paid {
        let invalid = || {
            let params = [("value", paid.amount.as_str().into())];
            Problem::new(Code::LedgerAmountInvalid, "", &params)
        };
        let amount = decimal(&paid.amount, PLACES).ok_or_else(invalid)?;
        // What was got for copies taken is written as money that leaves the lot.
        let amount = written(if quantity < 0 { -amount } else { amount });
        let entries = &mut transaction.ledger.entries;
        entries[0].amount = Some(amount.clone());
        entries[0].currency = Some(paid.currency.clone());
        balance(entries);
        parts.extend([amount, paid.currency.clone()]);
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let id = at.derived_id(&parts);
    let kind = if quantity < 0 { "dispose" } else { "acquire" };
    apply(
        store,
        &[
            operation(LEDGER, &id, kind, &transaction),
            touched(lot_id, at),
        ],
    )?;
    Ok(id)
}

/// Move copies from a lot to the lot of a holding, the one that holds it or a new one, or,
/// with no holding, out of the collection, as one `adjust` that states no money: a
/// correction, not a sale. Gives the transaction's id, none when the copies are in the lot
/// of the holding already, and the lot they are in after.
pub(crate) fn shift(
    store: &mut Store,
    lot_id: &str,
    copies: u32,
    holding: Option<&Holding>,
    at: &Time,
) -> Result<(Option<String>, Option<String>)> {
    let (id, to, changes) = shifted(store, lot_id, copies, holding, None, at)?;
    apply(store, &changes)?;
    Ok((id, to))
}

/// The changes `shift` makes, with the import the move corrects named on its transaction
/// where there is one, so undoing the import takes the copies back from where they are.
pub(crate) fn shifted(
    store: &mut Store,
    lot_id: &str,
    copies: u32,
    holding: Option<&Holding>,
    import_id: Option<&str>,
    at: &Time,
) -> Result<(Option<String>, Option<String>, Vec<Operation>)> {
    kept_lot(store, lot_id)?;
    let lots = open_lots(store)?;
    // The holding is one part of the id as its JSON, whose keys are in order.
    let (copies_text, target) = (copies.to_string(), holding.map(to_json));
    let mut parts = vec!["move", lot_id, &copies_text];
    parts.extend(target.as_deref());
    let id = at.derived_id(&parts);
    let (to, opened) = match holding {
        Some(holding) => {
            let (lot, opened) = lot_for(&lots, holding, || Ok(at.derived_id(&[&id, "lot"])), at)?;
            (Some(lot), opened)
        }
        None => (None, None),
    };
    if to.as_deref() == Some(lot_id) {
        return Ok((None, to, Vec::new()));
    }
    let joins_a_kept_lot = opened.is_none();
    let copies = i64::from(copies);
    let lines =
        std::iter::once((lot_id.to_owned(), -copies)).chain(to.clone().map(|lot| (lot, copies)));
    let mut transaction = Transaction::new(lines, opened.into_iter().collect(), at);
    transaction.ledger.import_id = import_id.map(str::to_owned);
    let mut changes = vec![
        operation(LEDGER, &id, "adjust", &transaction),
        touched(lot_id, at),
    ];
    if let Some(to) = to.as_ref().filter(|_| joins_a_kept_lot) {
        changes.push(touched(to, at));
    }
    Ok((Some(id), to, changes))
}

/// The gains and losses of every copy taken from the collection, as the ledger gives them,
/// each with what its lot's copies share, which names the card.
pub(crate) fn collection_gains(store: &mut Store) -> Result<Gains> {
    let read = sync::rows(store, LEDGER);
    failed(read.problems)?;
    let mut found = gains(&read.rows);
    let lots = rows::<LotRow>(store, HOLDINGS)?;
    for gain in &mut found.lots {
        let lot = lots.iter().find(|lot| lot.id == gain.holding_id);
        gain.holding = lot.map(|lot| lot.fields.holding.clone());
    }
    Ok(found)
}
