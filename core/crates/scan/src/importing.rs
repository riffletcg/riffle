//! Collection imports: a file read and matched against a release, kept with each row's
//! outcome, and the copies of its matched rows added to the collection, all as one
//! transaction; then run again against a corrected release, a row that fits several cards
//! or printings settled by the person's choice, or undone, each as one too.
//!
//! An import is a row of `imports` and each of the file's rows a row of `import_rows`, both
//! versioned and sealed as every other kind is. The copies an import adds are a ledger
//! transaction that names it: the copies whose cost the file states in one, bought for that
//! cost from the person's `cash`, and the rest in another, at no stated cost, so that a known
//! cost is never lost to an unknown one. A row matched to a printing keeps its copies as
//! that printing, with the card id, edition, art variation, and pitch the release gives it,
//! which the file may leave out, so a lot from another app's file is written to
//! `collection.csv` as one from the scanner is. Every id an import makes is derived from the
//! file, so two devices that import one file make the same rows and the same transaction,
//! and the service refuses the second transaction, so no copy is counted twice; the one
//! exception is a correction of a matched row's printing, a move of its copies, whose id
//! comes from its moment, as `move_copies`'s does. A preview reads and matches the file as
//! an import would, and keeps nothing.

use std::collections::{BTreeMap, HashMap, HashSet};

use riffle_core_api::{
    Alternative, Code, Collection, CollectionRow, Holding, How, Imported, LedgerEntry, Money,
    NameRow, Operation, Problem, ProductRow, ResolvedEntry, Severity, Stamp, saturate,
};
use riffle_core_lists::Resolver;
use riffle_core_math::money::{PLACES, decimal, written};
use riffle_core_store::{Result, Store};
use riffle_core_sync::kinds::{CREATE, HOLDINGS, IMPORT_ROWS, IMPORTS, LEDGER, SET_FIELDS};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Builder;

use crate::collections::{match_collection, read_collection};
use crate::ledger::{
    self, LotRow, Row, Transaction, apply, balance, held_lots, lot_for, open_lots, operation,
    touched,
};
use crate::moment::{Time, digest};

/// An import's row: the file it read, and when it was imported, run again, and undone.
#[derive(Serialize, Deserialize)]
struct ImportRecord {
    game: String,
    layout: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_name: Option<String>,
    /// SHA-256 of the file's text as UTF-8, in lower-case hexadecimal.
    sha256: String,
    /// The length of the file's text as UTF-8, in bytes.
    bytes: u64,
    imported_at: String,
    /// The release the rows were last matched against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rerun_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    undone_at: Option<String>,
    /// What the file's header said that was not read, such as a column no layout knows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    problems: Vec<Problem>,
    /// How many of the file's rows held no copies and were left out.
    #[serde(default, skip_serializing_if = "is_zero")]
    skipped_empty: u32,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// What became of one row of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Matched,
    Ambiguous,
    Unmatched,
    Unreadable,
    OtherGame,
}

/// A row of the file and what became of it.
#[derive(Serialize, Deserialize)]
struct ImportRowRecord {
    import_id: String,
    /// The line of the file the row starts on, counted from one.
    row: u32,
    status: Status,
    /// The row as it was read; absent when it could not be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raw: Option<CollectionRow>,
    /// Why it could not be read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    problems: Vec<Problem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    product_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    method: Option<How>,
    /// The cards an ambiguous row's name fits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    alternatives: Vec<Alternative>,
    /// The transaction that added the row's copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transaction_id: Option<String>,
    /// What the row's copies are held as, where it is not the row as it was read: the
    /// printing it was matched to, or the one the person chose for a row that fit several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    holding: Option<Holding>,
}

/// What a release says of the cards entries were matched to: the products they were pinned
/// to, by their ids, and the pitch of each item matched that has one, which every printing of
/// the item shares.
#[derive(Default)]
struct Pinned<'a> {
    products: HashMap<&'a str, &'a ProductRow>,
    pitches: HashMap<&'a str, u32>,
}

impl<'a> Pinned<'a> {
    /// What the products given say of the cards these entries were matched to.
    fn new(products: &'a [ProductRow], matched: &[ResolvedEntry]) -> Self {
        let wanted: HashSet<&str> = (matched.iter())
            .filter_map(|resolved| resolved.product_id.as_deref())
            .collect();
        let items: HashSet<&str> = (matched.iter())
            .filter_map(|resolved| resolved.item_id.as_deref())
            .collect();
        let mut pinned = Self::default();
        for product in products {
            if wanted.contains(product.product_id.as_str()) {
                pinned.products.insert(&product.product_id, product);
            }
            if let Some(pitch) = product.pitch
                && items.contains(product.item_id.as_str())
            {
                pinned.pitches.insert(&product.item_id, pitch);
            }
        }
        pinned
    }
}

/// A holding as a printing of the card a row was matched to: its pitch the card's, where the
/// card has one, and with a product its set, number, edition, and art variation the
/// product's, and its card id, frame, border, and promo the product's where the product has
/// them. Its game, name, and language stay the row's, which are the copies' own.
fn as_printed(holding: &Holding, product: Option<&ProductRow>, pitch: Option<u32>) -> Holding {
    let mut holding = holding.clone();
    let printing = &mut holding.printing;
    printing.pitch = pitch.or(printing.pitch);
    if let Some(product) = product {
        printing.set_code.clone_from(&product.set_code);
        printing.collector_number = Some(product.collector_number.clone());
        printing.edition.clone_from(&product.edition);
        printing.art_variation.clone_from(&product.art_variation);
        printing.card_id = product.card_id.clone().or(printing.card_id.take());
        printing.frame = product.frame.clone().or(printing.frame.take());
        printing.border = product.border.clone().or(printing.border.take());
        printing.promo = product.promo.or(printing.promo);
    }
    holding
}

impl ImportRowRecord {
    /// Take what matching the row found, and hold its copies as the card and printing it was
    /// matched to, by what the release says of them.
    fn matched(&mut self, resolved: &ResolvedEntry, pinned: &Pinned) {
        self.status = if resolved.item_id.is_some() {
            Status::Matched
        } else if resolved.alternatives.is_empty() {
            Status::Unmatched
        } else {
            Status::Ambiguous
        };
        self.item_id.clone_from(&resolved.item_id);
        self.product_id.clone_from(&resolved.product_id);
        self.method = resolved.how;
        self.alternatives.clone_from(&resolved.alternatives);
        if let Some(raw) = &self.raw {
            let product = (resolved.product_id.as_deref()).and_then(|id| pinned.products.get(id));
            let pitch = (resolved.item_id.as_deref()).and_then(|id| pinned.pitches.get(id));
            let printed = as_printed(&raw.holding, product.copied(), pitch.copied());
            self.holding = (printed != raw.holding).then_some(printed);
        }
    }
}

/// A version 8 UUID (RFC 9562) made from the first sixteen bytes of SHA-256 over the parts,
/// so the same parts always give the same id.
fn derived(parts: &[&str]) -> String {
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest("riffle-import", parts)[..16]);
    Builder::from_custom_bytes(bytes).into_uuid().to_string()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unknown(import_id: &str) -> Problem {
    Problem::new(
        Code::CollectionImportUnknown,
        "",
        &[("import_id", import_id.into())],
    )
}

/// An import's row, or a problem when the database holds none or it was undone.
fn standing(store: &mut Store, import_id: &str) -> Result<ImportRecord> {
    let imports = ledger::rows::<ImportRecord>(store, IMPORTS)?;
    let import = imports.into_iter().find(|import| import.id == import_id);
    let import = import.ok_or_else(|| unknown(import_id))?.fields;
    if import.undone_at.is_some() {
        let params = [("import_id", import_id.into())];
        return Err(Problem::new(Code::CollectionImportUndone, "", &params));
    }
    Ok(import)
}

/// The rows of an import, by their lines.
fn rows_of(store: &mut Store, import_id: &str) -> Result<Vec<Row<ImportRowRecord>>> {
    let mut rows = ledger::rows::<ImportRowRecord>(store, IMPORT_ROWS)?;
    rows.retain(|row| row.fields.import_id == import_id);
    rows.sort_by_key(|row| row.fields.row);
    Ok(rows)
}

/// The changes that add the copies of matched rows to the collection, and how many copies
/// they add: one transaction with the id given that names the import, for the copies at no
/// stated cost, and one with an id made from it for the copies whose cost the file states,
/// each line at its copies' cost, balanced in each currency by a line of the person's `cash`.
/// Each row that adds copies is given the id of the transaction that adds them, and each lot
/// opened is opened by the first transaction that adds to it. Rows that add none give no
/// transaction.
fn acquire(
    store: &mut Store,
    import_id: &str,
    transaction_id: &str,
    rows: &mut [&mut ImportRowRecord],
    at: &Time,
) -> Result<(Vec<Operation>, u32)> {
    let lots = open_lots(store)?;
    let priced_id = derived(&[transaction_id, "priced"]);
    // The copies each lot gains, by what one of them cost.
    let mut added: Vec<(String, Option<Money>, i64)> = Vec::new();
    let mut opened: Vec<LotRow> = Vec::new();
    for row in rows.iter_mut().filter(|row| row.status == Status::Matched) {
        if let Some(raw) = &row.raw {
            let holding = row.holding.as_ref().unwrap_or(&raw.holding);
            let opened_here = opened.iter().find(|lot| lot.holding.is_same(holding));
            let lot = match opened_here.and_then(|lot| lot.id.clone()) {
                Some(lot) => lot,
                None => {
                    let ordinal = opened.len().to_string();
                    let new_id = || Ok(derived(&[transaction_id, "lot", &ordinal]));
                    let (lot, opens) = lot_for(&lots, holding, new_id, at)?;
                    opened.extend(opens);
                    lot
                }
            };
            let cost = raw.unit_cost.clone();
            let same =
                |(held, each, _): &&mut (String, Option<Money>, i64)| *held == lot && *each == cost;
            match added.iter_mut().find(same) {
                Some((_, _, quantity)) => *quantity += i64::from(raw.quantity),
                None => added.push((lot, cost.clone(), i64::from(raw.quantity))),
            }
            let id = if cost.is_some() {
                priced_id.as_str()
            } else {
                transaction_id
            };
            row.transaction_id = Some(id.to_owned());
        }
    }
    let opened_ids: Vec<String> = opened.iter().filter_map(|lot| lot.id.clone()).collect();
    let mut joined: Vec<String> = Vec::new();
    for (lot, _, _) in &added {
        if !opened_ids.contains(lot) && !joined.contains(lot) {
            joined.push(lot.clone());
        }
    }
    let copies: i64 = added.iter().map(|(_, _, quantity)| quantity).sum();
    let (priced, unpriced): (Vec<_>, Vec<_>) = added.into_iter().partition(|line| line.1.is_some());
    let mut changes = Vec::new();
    for (id, lines) in [(transaction_id, unpriced), (priced_id.as_str(), priced)] {
        if !lines.is_empty() {
            let (here, rest): (Vec<LotRow>, Vec<LotRow>) = opened
                .into_iter()
                .partition(|lot| (lines.iter()).any(|(held, _, _)| lot.id.as_ref() == Some(held)));
            opened = rest;
            let quantities = lines
                .iter()
                .map(|(lot, _, quantity)| (lot.clone(), *quantity));
            let mut transaction = Transaction::new(quantities, here, at);
            transaction.ledger.import_id = Some(import_id.to_owned());
            paid(&mut transaction.ledger.entries, &lines);
            changes.push(operation(LEDGER, id, "acquire", &transaction));
        }
    }
    changes.extend(joined.iter().map(|lot| touched(lot, at)));
    Ok((changes, u32::try_from(copies).unwrap_or(u32::MAX)))
}

/// State on each line what its copies cost, when one of them has a cost, and add the line of
/// the person's `cash` that pays for them in each currency.
fn paid(entries: &mut Vec<LedgerEntry>, lines: &[(String, Option<Money>, i64)]) {
    for (entry, (_, cost, quantity)) in entries.iter_mut().zip(lines) {
        let each = cost
            .as_ref()
            .and_then(|cost| Some((decimal(&cost.amount, PLACES)?, cost)));
        if let Some((each, cost)) = each {
            entry.amount = Some(written(each * i128::from(*quantity)));
            entry.currency = Some(cost.currency.clone());
        }
    }
    balance(entries);
}

/// What an import's rows count, the copies a step added or took back, and what the import
/// keeps of the file it read.
fn counted(
    import: (String, &ImportRecord),
    rows: &[&ImportRowRecord],
    copies: u32,
    release: Option<String>,
) -> Imported {
    let (import_id, record) = import;
    let count = |status| saturate(rows.iter().filter(|row| row.status == status).count());
    Imported {
        stamp: Stamp::new(release),
        import_id: Some(import_id),
        layout: Some(record.layout.clone()),
        warnings: record.problems.clone(),
        matched: count(Status::Matched),
        ambiguous: count(Status::Ambiguous),
        unmatched: count(Status::Unmatched),
        unreadable: count(Status::Unreadable),
        other_game: count(Status::OtherGame),
        skipped_empty: record.skipped_empty,
        copies,
        problems: Vec::new(),
    }
}

/// The line a problem with a collection file's row is about, from its path `/lines/<n>`.
fn line_of(problem: &Problem) -> Option<u32> {
    problem.path.strip_prefix("/lines/")?.parse().ok()
}

/// The file's rows as an import keeps them: each row read, with what it matched, and each
/// row that could not be read, with why, in the order of the file.
fn file_rows(
    import_id: &str,
    game: &str,
    collection: &Collection,
    matched: &[ResolvedEntry],
    pinned: &Pinned,
) -> Vec<ImportRowRecord> {
    let by_line: BTreeMap<u32, &ResolvedEntry> = matched
        .iter()
        .map(|resolved| (resolved.entry.line, resolved))
        .collect();
    let new = |row: u32, status| ImportRowRecord {
        import_id: import_id.to_owned(),
        row,
        status,
        raw: None,
        problems: Vec::new(),
        item_id: None,
        product_id: None,
        method: None,
        alternatives: Vec::new(),
        transaction_id: None,
        holding: None,
    };
    let mut rows: BTreeMap<u32, ImportRowRecord> = BTreeMap::new();
    for read in &collection.rows {
        let mut row = new(read.line, Status::OtherGame);
        row.raw = Some(read.clone());
        if read.holding.printing.game == game
            && let Some(resolved) = by_line.get(&read.line)
        {
            row.matched(resolved, pinned);
        }
        rows.insert(read.line, row);
    }
    for problem in collection
        .problems
        .iter()
        .filter(|problem| problem.severity == Severity::Error)
    {
        if let Some(line) = line_of(problem) {
            let row = rows
                .entry(line)
                .or_insert_with(|| new(line, Status::Unreadable));
            row.problems.push(problem.clone());
        }
    }
    rows.into_values().collect()
}

/// A collection file read and matched for an import, before anything is kept: the import's
/// id, its row, and the file's rows. Its time is the step's to set.
struct Prepared {
    import_id: String,
    record: ImportRecord,
    rows: Vec<ImportRowRecord>,
}

/// Read a collection file for a game, its prices in the currency named where it names none,
/// and match its rows against a release, as an import does. A file imported for the game
/// already, and not undone, is refused.
fn prepare(
    store: &mut Store,
    game: &str,
    text: &str,
    file_name: Option<String>,
    currency: Option<&str>,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
) -> Result<Prepared> {
    let collection = read_collection(text, currency);
    let Some(layout) = collection.layout.clone() else {
        let unread = collection.problems.into_iter().next();
        return Err(unread.unwrap_or_else(|| {
            Problem::new(Code::CollectionLayoutUnknown, "", &[("header", "".into())])
        }));
    };
    let sha256 = hex(&Sha256::digest(text.as_bytes()));
    let earlier = ledger::rows::<ImportRecord>(store, IMPORTS)?;
    let same_file: Vec<_> = (earlier.iter())
        .filter(|import| import.fields.game == game && import.fields.sha256 == sha256)
        .collect();
    if let Some(standing) = same_file
        .iter()
        .find(|import| import.fields.undone_at.is_none())
    {
        let params = [("import_id", standing.id.as_str().into())];
        return Err(Problem::new(Code::CollectionImportExists, "", &params));
    }
    // A file imported again after its import was undone is a new import.
    let import_id = derived(&["import", game, &sha256, &same_file.len().to_string()]);
    let matched = match_collection(&collection, game, resolver, release.clone());
    let pinned = Pinned::new(resolver.products(), &matched.entries);
    let rows = file_rows(&import_id, game, &collection, &matched.entries, &pinned);
    let record = ImportRecord {
        game: game.to_owned(),
        layout,
        file_name,
        sha256,
        bytes: text.len() as u64,
        imported_at: String::new(),
        release,
        rerun_at: None,
        undone_at: None,
        problems: (collection.problems.into_iter())
            .filter(|problem| problem.severity == Severity::Warning)
            .collect(),
        skipped_empty: collection.skipped_empty,
    };
    Ok(Prepared {
        import_id,
        record,
        rows,
    })
}

/// What importing a collection file would do, with nothing kept: the import's id, how its
/// rows would be matched, and how many copies it would add, or the problem that would refuse
/// it.
pub(crate) fn preview(
    store: &mut Store,
    game: &str,
    text: &str,
    currency: Option<&str>,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
) -> Result<Imported> {
    let prepared = prepare(store, game, text, None, currency, resolver, release.clone())?;
    let rows: Vec<&ImportRowRecord> = prepared.rows.iter().collect();
    let added = (rows.iter())
        .filter(|row| row.status == Status::Matched)
        .filter_map(|row| row.raw.as_ref().map(|raw| raw.quantity))
        .fold(0_u32, u32::saturating_add);
    let import = (prepared.import_id.clone(), &prepared.record);
    Ok(counted(import, &rows, added, release))
}

/// Read a collection file for a game, its prices in the currency named where it names none,
/// match its rows against a release, and keep the import, its rows, and the copies of the
/// rows matched, as one transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) fn import(
    store: &mut Store,
    game: &str,
    text: &str,
    file_name: Option<String>,
    currency: Option<&str>,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
    at: &Time,
) -> Result<Imported> {
    let prepared = prepare(
        store,
        game,
        text,
        file_name,
        currency,
        resolver,
        release.clone(),
    )?;
    let Prepared {
        import_id,
        mut record,
        mut rows,
    } = prepared;
    record.imported_at.clone_from(&at.text);
    let transaction_id = derived(&[&import_id, "acquire"]);
    let mut matched_rows: Vec<&mut ImportRowRecord> = rows.iter_mut().collect();
    let (acquired, copies) = acquire(store, &import_id, &transaction_id, &mut matched_rows, at)?;
    let mut changes = vec![operation(IMPORTS, &import_id, CREATE, &record)];
    for row in &rows {
        let row_id = derived(&[&import_id, "row", &row.row.to_string()]);
        changes.push(operation(IMPORT_ROWS, &row_id, CREATE, row));
    }
    changes.extend(acquired);
    apply(store, &changes)?;
    Ok(counted(
        (import_id, &record),
        &rows.iter().collect::<Vec<_>>(),
        copies,
        release,
    ))
}

/// Match an import's rows that matched nothing, or more than one card, against a release
/// again, and add the copies of those that match now, as one transaction.
pub(crate) fn rerun(
    store: &mut Store,
    import_id: &str,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
    at: &Time,
) -> Result<Imported> {
    let import = standing(store, import_id)?;
    let mut rows = rows_of(store, import_id)?;
    let again = |row: &&mut Row<ImportRowRecord>| {
        matches!(row.fields.status, Status::Ambiguous | Status::Unmatched)
    };
    let collection = Collection {
        rows: rows
            .iter_mut()
            .filter(again)
            .filter_map(|row| row.fields.raw.clone())
            .collect(),
        ..Collection::default()
    };
    let matched = match_collection(&collection, &import.game, resolver, release.clone());
    let pinned = Pinned::new(resolver.products(), &matched.entries);
    let by_line: BTreeMap<u32, &ResolvedEntry> = (matched.entries.iter())
        .map(|resolved| (resolved.entry.line, resolved))
        .collect();
    let mut changed: Vec<&mut Row<ImportRowRecord>> = rows.iter_mut().filter(again).collect();
    for row in &mut changed {
        if let Some(resolved) = by_line.get(&row.fields.row) {
            row.fields.matched(resolved, &pinned);
        }
    }
    let lines: Vec<String> = (changed.iter())
        .filter(|row| row.fields.status == Status::Matched)
        .map(|row| row.fields.row.to_string())
        .collect();
    let transaction_id = derived(&[
        import_id,
        "rerun",
        release.as_deref().unwrap_or_default(),
        &lines.join(","),
    ]);
    let mut fields: Vec<&mut ImportRowRecord> =
        changed.iter_mut().map(|row| &mut row.fields).collect();
    let (acquired, copies) = acquire(store, import_id, &transaction_id, &mut fields, at)?;
    let rerun = json!({"release": release, "rerun_at": at.text});
    let mut changes = vec![operation(IMPORTS, import_id, SET_FIELDS, &rerun)];
    changes.extend(
        changed
            .iter()
            .map(|row| operation(IMPORT_ROWS, &row.id, SET_FIELDS, &row.fields)),
    );
    changes.extend(acquired);
    apply(store, &changes)?;
    let all: Vec<&ImportRowRecord> = rows.iter().map(|row| &row.fields).collect();
    Ok(counted(
        (import_id.to_owned(), &import),
        &all,
        copies,
        release,
    ))
}

/// Settle a row of an import to the card the person chose: an item and, when they chose a
/// printing, the id of its product among those given, which must be a printing of that item
/// and, where the row fit several, one of them. A row waits for a choice when it fit several
/// cards, or when it was matched to a card whose set and number fit several of its printings;
/// the second may be chosen again, to correct it. Only that row changes: its copies are held
/// as the card chosen, in the printing chosen, with the row's finish, condition, and
/// language, and the card's pitch. A row that fit several cards has its copies added; a
/// matched row's are moved from the lot that holds them by an `adjust`. Either transaction
/// names the import, so undoing the import takes them back.
pub(crate) fn settle(
    store: &mut Store,
    import_id: &str,
    line: u32,
    item_id: &str,
    product_id: Option<&str>,
    products: &[ProductRow],
    at: &Time,
) -> Result<Imported> {
    let import = standing(store, import_id)?;
    let mut rows = rows_of(store, import_id)?;
    let Some(at_row) = rows.iter().position(|row| row.fields.row == line) else {
        let params = [("import_id", import_id.into()), ("row", line.into())];
        return Err(Problem::new(Code::CollectionRowUnknown, "", &params));
    };
    let row = &mut rows[at_row];
    let alternatives = &row.fields.alternatives;
    let printings_offered = (alternatives.iter()).any(|offered| offered.product_id.is_some());
    let held = match row.fields.status {
        Status::Ambiguous => None,
        Status::Matched if printings_offered => {
            let raw = row.fields.raw.as_ref().map(|raw| &raw.holding);
            row.fields.holding.as_ref().or(raw).cloned()
        }
        _ => {
            let params = [("row", line.into())];
            return Err(Problem::new(Code::CollectionRowNotWaiting, "", &params));
        }
    };
    let product = product_id.map(|id| products.iter().find(|product| product.product_id == id));
    let offered = alternatives.iter().find(|alternative| {
        let printing = alternative.product_id.as_deref();
        alternative.item_id == item_id
            && printing.is_none_or(|offered| product_id == Some(offered))
            && product
                .is_none_or(|product| product.is_some_and(|product| product.item_id == item_id))
    });
    let (Some(offered), Some(raw)) = (offered, &row.fields.raw) else {
        let params = [("row", line.into()), ("item_id", item_id.into())];
        return Err(Problem::new(Code::CollectionChoiceNotOffered, "", &params));
    };
    let pitch = (products.iter())
        .filter(|product| product.item_id == item_id)
        .find_map(|product| product.pitch);
    let mut holding = as_printed(&raw.holding, product.flatten(), pitch);
    holding.printing.name.clone_from(&offered.name);
    let quantity = raw.quantity;
    let fields = &mut row.fields;
    fields.status = Status::Matched;
    fields.item_id = Some(item_id.to_owned());
    fields.product_id = product_id.map(str::to_owned);
    fields.method = Some(How::Chosen);
    fields.holding = Some(holding.clone());
    let (ledger, copies) = match held {
        None => {
            let transaction_id = derived(&[import_id, "settle", &line.to_string()]);
            acquire(store, import_id, &transaction_id, &mut [fields], at)?
        }
        Some(held) => {
            // Every holding an import adds copies of has a lot, which is kept when emptied.
            let lots = ledger::rows::<LotRow>(store, HOLDINGS)?;
            let missing = || {
                let params = [("entity", HOLDINGS.into()), ("row_id", "".into())];
                Err(Problem::new(Code::SyncRowMissing, "", &params))
            };
            let (from, _) = lot_for(&lots, &held, missing, at)?;
            let (_, _, moved) =
                ledger::shifted(store, &from, quantity, Some(&holding), Some(import_id), at)?;
            (moved, 0)
        }
    };
    let mut changes = vec![operation(IMPORT_ROWS, &row.id, SET_FIELDS, &row.fields)];
    changes.extend(ledger);
    apply(store, &changes)?;
    let all: Vec<&ImportRowRecord> = rows.iter().map(|row| &row.fields).collect();
    Ok(counted(
        (import_id.to_owned(), &import),
        &all,
        copies,
        import.release.clone(),
    ))
}

/// Take back every copy an import and its runs added, as one transaction that names the
/// import, and mark it undone. A lot left with no copies is kept, with none. When the
/// collection no longer holds the copies, because some were sold or moved since, nothing is
/// done.
pub(crate) fn undo(store: &mut Store, import_id: &str, at: &Time) -> Result<Imported> {
    let import = standing(store, import_id)?;
    let mut added: BTreeMap<String, i64> = BTreeMap::new();
    for transaction in ledger::rows::<Transaction>(store, LEDGER)? {
        let ledger = transaction.fields.ledger;
        if ledger.import_id.as_deref() == Some(import_id) {
            for (lot, quantity) in ledger.lots() {
                *added.entry(lot.to_owned()).or_default() += quantity;
            }
        }
    }
    added.retain(|_, quantity| *quantity > 0);
    let lots = held_lots(store)?;
    let copies: i64 = added.values().sum();
    let mut changes = Vec::new();
    if !added.is_empty() {
        let lines = added.iter().map(|(lot, quantity)| (lot.clone(), -quantity));
        let mut transaction = Transaction::new(lines, Vec::new(), at);
        transaction.ledger.import_id = Some(import_id.to_owned());
        changes.push(operation(
            LEDGER,
            &derived(&[import_id, "undo"]),
            "adjust",
            &transaction,
        ));
        let held = lots.iter().filter(|lot| added.contains_key(&lot.id));
        changes.extend(held.map(|lot| touched(&lot.id, at)));
    }
    changes.push(operation(
        IMPORTS,
        import_id,
        SET_FIELDS,
        &json!({"undone_at": at.text}),
    ));
    apply(store, &changes)?;
    let rows = rows_of(store, import_id)?;
    let all: Vec<&ImportRowRecord> = rows.iter().map(|row| &row.fields).collect();
    Ok(counted(
        (import_id.to_owned(), &import),
        &all,
        u32::try_from(copies).unwrap_or(u32::MAX),
        import.release.clone(),
    ))
}
