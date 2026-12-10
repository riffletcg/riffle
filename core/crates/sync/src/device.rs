//! The device's side of every step, as work on its tables inside one transaction.

use std::collections::{BTreeMap, BTreeSet};

use riffle_core_api::{
    AcceptedChange, Answer, AnswerKind, Change, Code, EntityDigest, Keyring, LedgerTransaction,
    Notice, Operation, Problem, PullKind, Pulled, Record, SyncState, VERSION, saturate,
};
use riffle_core_crypto::{decrypt_row, encrypt_row, new_id};
use riffle_core_math::ledger;
use riffle_core_store::{Queued, Result, Row, Tables};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::PROTOCOL;
use crate::fields::{self, Fields};
use crate::kinds::{self, CREATE, DELETE, HOLDINGS, LEDGER, LIST_VERSIONS, SET_FIELDS};

/// The facts the database keeps about itself.
pub(crate) const SPACE: &str = "space";
const APPLIED: &str = "applied";
const STATE: &str = "state";

/// The states that outlast a step. With none of them the queue says what comes next.
const DOWNLOAD: &str = "download";
const UPDATE_REQUIRED: &str = "update_required";
const ERASED: &str = "erased";

pub(crate) fn problem(code: Code, params: &[(&str, riffle_core_api::Value)]) -> Problem {
    Problem::new(code, "", params)
}

/// The digest of an entity's rows: how many there are, and SHA-256, in hexadecimal, over a
/// line `id`, a tab, the version, and a newline for each row, in the order of the ids' bytes.
/// The rows may come in any order; they are put in that order here.
pub fn digest<'a>(entity: &str, rows: impl IntoIterator<Item = (&'a str, u32)>) -> EntityDigest {
    let mut rows: Vec<(&str, u32)> = rows.into_iter().collect();
    // Text is ordered by its bytes.
    rows.sort_unstable();
    let mut hash = Sha256::new();
    for (id, version) in &rows {
        hash.update(format!("{id}\t{version}\n"));
    }
    let count = saturate(rows.len());
    let hex = |byte: &u8| format!("{byte:02x}");
    EntityDigest {
        entity: entity.to_owned(),
        count,
        digest: hash.finalize().iter().map(hex).collect(),
    }
}

/// What a step did, for `Progress`.
pub(crate) struct Standing {
    pub state: SyncState,
    pub applied: u64,
    pub queued: u32,
    pub things_waiting: u32,
    pub notices: u32,
}

/// Where the device stands. This needs no space, so it also answers for a database that
/// was erased.
pub(crate) fn standing(tables: &Tables) -> Result<Standing> {
    let queue = tables.queue()?;
    let queued = queue.len();
    // The changes of one thing the person did count once; a change that names none, alone.
    let things: BTreeSet<&str> = (queue.iter())
        .map(|change| change.act.as_deref().unwrap_or(&change.change_id))
        .collect();
    let state = match tables.meta(STATE)?.as_deref() {
        Some(ERASED) => SyncState::Erased,
        Some(DOWNLOAD) => SyncState::Download,
        Some(UPDATE_REQUIRED) => SyncState::UpdateRequired,
        _ if queued > 0 => SyncState::Send,
        _ => SyncState::Idle,
    };
    let applied = tables
        .meta(APPLIED)?
        .and_then(|applied| applied.parse().ok());
    Ok(Standing {
        state,
        applied: applied.unwrap_or(0),
        queued: saturate(queued),
        things_waiting: saturate(things.len()),
        notices: saturate(tables.notices()?.len()),
    })
}

/// A device's tables and the space they hold, and the thing the person is doing, when a
/// step is one, which every change the step queues names.
pub(crate) struct Device<'a> {
    tables: &'a Tables<'a>,
    space: String,
    act: Option<String>,
}

impl<'a> Device<'a> {
    pub fn open(tables: &'a Tables<'a>) -> Result<Self> {
        let unbound = || problem(Code::StoreWrongSpace, &[("space_id", "".into())]);
        let space = tables.meta(SPACE)?.ok_or_else(unbound)?;
        Ok(Self {
            tables,
            space,
            act: None,
        })
    }

    /// Open the device for one thing the person does, with a new id for it.
    pub fn acting(tables: &'a Tables<'a>) -> Result<Self> {
        Ok(Self {
            act: Some(new_id()?),
            ..Self::open(tables)?
        })
    }

    fn contents(row: &Row) -> Fields {
        fields::read(&row.record).unwrap_or_default()
    }

    fn notify(&self, kind: &str, entity: &str, row_id: &str, detail: Value) -> Result<()> {
        self.tables
            .notify(kind, entity, row_id, &detail.to_string())
    }

    fn drop_queued(&self, entity: &str, row_id: &str) -> Result<Vec<Queued>> {
        let queued = self.tables.queued_for(entity, row_id)?;
        for change in &queued {
            self.tables.dequeue(change.position)?;
        }
        Ok(queued)
    }

    fn enqueue(&self, row: (&str, &str), operation: &str, needs: Option<&str>) -> Result<String> {
        self.enqueue_for(self.act.as_deref(), row, operation, needs)
    }

    /// Queue a change as part of a thing the person did, if it is one.
    fn enqueue_for(
        &self,
        act: Option<&str>,
        row: (&str, &str),
        operation: &str,
        needs: Option<&str>,
    ) -> Result<String> {
        let change_id = new_id()?;
        let (entity, row_id) = row;
        (self.tables).enqueue(&change_id, entity, row_id, operation, needs, act)?;
        Ok(change_id)
    }

    // What a person did, applied here first.

    /// Apply an operation to the local rows and queue it for the service.
    pub fn apply(&self, operation: &Operation) -> Result<String> {
        let (entity, name) = (operation.entity.as_str(), operation.operation.as_str());
        if !kinds::known(entity, name) {
            let params = [("entity", entity.into()), ("operation", name.into())];
            return Err(problem(Code::SyncUnknownOperation, &params));
        }
        let invalid = || problem(Code::SyncInvalidFields, &[("entity", entity.into())]);
        let given = fields::read(&operation.fields).ok_or_else(invalid)?;
        let id = match &operation.row_id {
            Some(id) => id.clone(),
            None => new_id()?,
        };
        if kinds::appended(entity) {
            self.append(entity, &id, name, given)?;
        } else {
            match name {
                CREATE => self.create(entity, &id, &given, None)?,
                DELETE => self.delete(entity, &id)?,
                _ => self.set_fields(entity, &id, name, &given)?,
            }
        }
        Ok(id)
    }

    fn missing(entity: &str, id: &str) -> Problem {
        let params = [("entity", entity.into()), ("row_id", id.into())];
        problem(Code::SyncRowMissing, &params)
    }

    fn unused(&self, entity: &str, id: &str) -> Result<()> {
        if self.tables.row(entity, id)?.is_some() {
            let params = [("entity", entity.into()), ("row_id", id.into())];
            return Err(problem(Code::SyncRowExists, &params));
        }
        Ok(())
    }

    fn live(&self, entity: &str, id: &str) -> Result<Row> {
        let row = self.tables.row(entity, id)?.filter(|row| !row.deleted);
        row.ok_or_else(|| Self::missing(entity, id))
    }

    fn new_row(entity: &str, id: &str, contents: &Fields) -> Row {
        Row {
            entity: entity.to_owned(),
            id: id.to_owned(),
            version: 0,
            number: 0,
            record: fields::write(contents),
            base: None,
            deleted: false,
        }
    }

    fn create(&self, entity: &str, id: &str, contents: &Fields, needs: Option<&str>) -> Result<()> {
        self.unused(entity, id)?;
        self.tables.put_row(&Self::new_row(entity, id, contents))?;
        self.enqueue((entity, id), CREATE, needs).map(drop)
    }

    fn set_fields(&self, entity: &str, id: &str, operation: &str, changes: &Fields) -> Result<()> {
        let mut row = self.live(entity, id)?;
        let before = Self::contents(&row);
        let after = fields::patched(&before, changes);
        if after == before {
            return Ok(());
        }
        row.record = fields::write(&after);
        self.tables.put_row(&row)?;
        // One change waits for a row at a time: an edit joins the change that has not been
        // sent, and only an edit made while a change is on its way starts another.
        let waiting = self.tables.queued_for(entity, id)?;
        match waiting.last().filter(|last| last.sent.is_none()) {
            Some(last) if last.operation == CREATE || last.operation == operation => Ok(()),
            Some(last) => self.tables.set_operation(last.position, SET_FIELDS),
            None => self.enqueue((entity, id), operation, None).map(drop),
        }
    }

    fn delete(&self, entity: &str, id: &str) -> Result<()> {
        let mut row = self.live(entity, id)?;
        let held = self.tables.quantity(id)?;
        if entity == HOLDINGS && held != 0 {
            // A lot's copies are in the ledger, and deleting the lot would hide them.
            let params = [("holding_id", id.into()), ("held", held.into())];
            return Err(problem(Code::SyncLotHoldsCopies, &params));
        }
        let waiting = self.tables.queued_for(entity, id)?;
        for unsent in waiting.iter().filter(|change| change.sent.is_none()) {
            self.tables.dequeue(unsent.position)?;
        }
        let on_its_way = waiting.iter().any(|change| change.sent.is_some());
        if row.version == 0 && !on_its_way {
            // The service never heard of the row, so there is nothing to tell it.
            return self.tables.remove_row(entity, id);
        }
        row.deleted = true;
        self.tables.put_row(&row)?;
        self.enqueue((entity, id), DELETE, None).map(drop)
    }

    fn append(&self, entity: &str, id: &str, operation: &str, mut contents: Fields) -> Result<()> {
        let invalid = || problem(Code::SyncInvalidFields, &[("entity", entity.into())]);
        self.unused(entity, id)?;
        let mut opened = Vec::new();
        let mut entries = Vec::new();
        if entity == LEDGER {
            for holding in contents
                .remove("holdings")
                .iter()
                .flat_map(|lots| lots.as_array())
                .flatten()
            {
                let mut lot = holding.as_object().cloned().ok_or_else(invalid)?;
                let lot_id = lot
                    .remove("id")
                    .and_then(|id| id.as_str().map(str::to_owned));
                opened.push((lot_id.ok_or_else(invalid)?, lot));
            }
            // A transaction names its kind, which is the operation that wrote it.
            let kind = contents.entry("kind").or_insert_with(|| operation.into());
            if kind.as_str() != Some(operation) {
                return Err(invalid());
            }
            let transaction: LedgerTransaction =
                serde_json::from_value(Value::Object(contents.clone())).map_err(|_| invalid())?;
            if let Some(problem) = ledger::check(&transaction).into_iter().next() {
                return Err(problem);
            }
            entries = fields::entries(&contents).ok_or_else(invalid)?;
            self.affordable(&entries)?;
        }
        if entity == LIST_VERSIONS && !contents.get("list_id").is_some_and(Value::is_string) {
            return Err(invalid());
        }
        self.tables.put_row(&Self::new_row(entity, id, &contents))?;
        let change_id = self.enqueue((entity, id), operation, None)?;
        if entity == LEDGER {
            self.keep_entries(id, operation, &entries)?;
        }
        // A lot the transaction opens is sent only once the transaction is accepted, so a
        // refused transaction leaves no empty lot behind.
        for (lot_id, lot) in &opened {
            self.create(HOLDINGS, lot_id, lot, Some(&change_id))?;
        }
        Ok(())
    }

    /// Whether the lots can give what a transaction takes, as far as this device knows.
    fn affordable(&self, entries: &[(String, i64)]) -> Result<()> {
        let mut lots: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
        for (holding, quantity) in entries {
            let (net, taken) = lots.entry(holding).or_default();
            *net += quantity;
            *taken += (-quantity).max(0);
        }
        for (holding, (net, taken)) in lots {
            if self.tables.consumed_by(holding)?.is_some() {
                let params = [("holding_id", holding.into())];
                return Err(problem(Code::SyncLotConsumed, &params));
            }
            let held = self.tables.quantity(holding)?;
            if taken > 0 && held + net < 0 {
                let params = [
                    ("holding_id", holding.into()),
                    ("held", held.into()),
                    ("wanted", taken.into()),
                ];
                return Err(problem(Code::SyncNotEnough, &params));
            }
        }
        Ok(())
    }

    fn keep_entries(&self, id: &str, operation: &str, entries: &[(String, i64)]) -> Result<()> {
        self.tables.put_entries(id, entries)?;
        if kinds::consuming(operation) {
            for holding in fields::taken(entries) {
                self.tables.consume(holding, id)?;
            }
        }
        Ok(())
    }

    // The round with the service.

    /// The changes to send now, oldest first, each marked as on its way.
    pub fn outgoing(
        &self,
        keyring: &Keyring,
        client_version: &str,
        limit: u32,
    ) -> Result<Vec<Change>> {
        if matches!(self.tables.meta(STATE)?.as_deref(), Some(DOWNLOAD | ERASED)) {
            return Ok(Vec::new());
        }
        let queue = self.tables.queue()?;
        let waiting: BTreeSet<&str> = queue
            .iter()
            .map(|change| change.change_id.as_str())
            .collect();
        let mut rows = BTreeSet::new();
        let mut changes = Vec::new();
        for queued in &queue {
            // Only the oldest change for a row can be sent: a later one was made on a
            // version the service has not given yet.
            let oldest = rows.insert((queued.entity.as_str(), queued.row_id.as_str()));
            let held_back = queued
                .needs
                .as_deref()
                .is_some_and(|needs| waiting.contains(needs));
            if oldest && !held_back && changes.len() < limit as usize {
                match self.tables.row(&queued.entity, &queued.row_id)? {
                    Some(row) => {
                        changes.push(self.change(queued, &row, keyring, client_version)?)
                    }
                    None => self.tables.dequeue(queued.position)?,
                }
            }
        }
        Ok(changes)
    }

    fn change(
        &self,
        queued: &Queued,
        row: &Row,
        keyring: &Keyring,
        client_version: &str,
    ) -> Result<Change> {
        let deleting = queued.operation == DELETE;
        let readable = keyring.readable.contains(&row.entity);
        let current = (!deleting && !readable).then(|| keyring.current.clone());
        // A change is sent again as it was first sent, under the key it was first sealed
        // under, so that the service's answer to either sending is true of both.
        let (record, key_id) = match &queued.sent {
            Some(sent) => (sent.clone(), queued.key_id.clone().or(current)),
            None => {
                let record = if deleting {
                    String::new()
                } else {
                    row.record.clone()
                };
                self.tables
                    .set_sent(queued.position, Some(&record), current.as_deref())?;
                (record, current)
            }
        };
        let appended = kinds::appended(&queued.entity);
        let version = if appended { 1 } else { row.version + 1 };
        let payload = match (deleting, &key_id) {
            (true, _) => None,
            (false, Some(key_id)) => Some(self.seal(keyring, key_id, row, version, &record)?),
            (false, None) => Some(record.clone()),
        };
        let consumes = if queued.entity == LEDGER && kinds::consuming(&queued.operation) {
            let entries = fields::read(&record).and_then(|contents| fields::entries(&contents));
            let entries = entries.unwrap_or_default();
            fields::taken(&entries).map(str::to_owned).collect()
        } else {
            Vec::new()
        };
        Ok(Change {
            change_id: queued.change_id.clone(),
            space_id: self.space.clone(),
            entity: queued.entity.clone(),
            row_id: queued.row_id.clone(),
            base_version: (!appended).then_some(row.version),
            operation: queued.operation.clone(),
            key_id,
            payload,
            consumes,
            protocol_version: PROTOCOL,
            client_version: client_version.to_owned(),
            core_version: VERSION.to_owned(),
        })
    }

    /// A row's contents as ciphertext under a key of the space.
    fn seal(
        &self,
        keyring: &Keyring,
        key_id: &str,
        row: &Row,
        version: u32,
        record: &str,
    ) -> Result<String> {
        let unknown = || problem(Code::CryptoKeyUnknown, &[("key_id", key_id.into())]);
        let key = keyring.keys.iter().find(|key| key.key_id == key_id);
        let sealed = encrypt_row(
            key.ok_or_else(unknown)?,
            &self.space,
            &row.id,
            version,
            record,
        );
        match (sealed.sealed, sealed.problems.into_iter().next()) {
            (Some(sealed), None) => Ok(sealed),
            (_, Some(problem)) => Err(problem),
            (None, None) => Err(unknown()),
        }
    }

    /// A row's contents as they arrive, read into fields.
    fn unsealed(
        &self,
        keyring: &Keyring,
        row: (&str, &str),
        version: u32,
        key_id: Option<&str>,
        payload: &str,
    ) -> Result<Fields> {
        let unreadable = || {
            let params = [("entity", row.0.into()), ("row_id", row.1.into())];
            problem(Code::SyncUnreadable, &params)
        };
        let text = match key_id {
            Some(key_id) => {
                let opened =
                    decrypt_row(&keyring.keys, key_id, &self.space, row.1, version, payload);
                let unknown = |problem: &Problem| problem.code == Code::CryptoKeyUnknown.as_str();
                match (opened.opened, opened.problems.into_iter().next()) {
                    (Some(text), _) => text,
                    // A key the device lacks is the host's to fetch, so it is named as it is.
                    (None, Some(problem)) if unknown(&problem) => return Err(problem),
                    _ => return Err(unreadable()),
                }
            }
            // Only data the owner made readable may arrive in the clear.
            None if keyring.readable.iter().any(|readable| readable == row.0) => payload.to_owned(),
            None => return Err(unreadable()),
        };
        fields::read(&text).ok_or_else(unreadable)
    }

    /// Take the service's answers to the changes that were sent.
    pub fn settle(&self, keyring: &Keyring, answers: &[Answer]) -> Result<()> {
        for answer in answers {
            let sent = self.tables.queued(&answer.change_id)?;
            match (answer.kind, sent.filter(|change| change.sent.is_some())) {
                (AnswerKind::Erased, _) => return self.erase(),
                (AnswerKind::UpdateRequired, _) => {
                    // The whole queue is kept as it is, to be sent again once the client
                    // is one the service takes writes from.
                    for queued in self.tables.queue()? {
                        self.tables.set_sent(queued.position, None, None)?;
                    }
                    return self.tables.set_meta(STATE, UPDATE_REQUIRED);
                }
                (_, Some(queued)) => self.answered(keyring, answer, &queued)?,
                (_, None) => {}
            }
        }
        Ok(())
    }

    fn answered(&self, keyring: &Keyring, answer: &Answer, queued: &Queued) -> Result<()> {
        let Some(mut row) = self.tables.row(&queued.entity, &queued.row_id)? else {
            return self.tables.dequeue(queued.position);
        };
        match (answer.kind, answer.version) {
            (AnswerKind::Accepted, Some(version)) => {
                self.tables.dequeue(queued.position)?;
                if self.tables.meta(STATE)?.as_deref() == Some(UPDATE_REQUIRED) {
                    self.tables.set_meta(STATE, "")?;
                }
                if queued.operation == DELETE {
                    return self.tables.remove_row(&row.entity, &row.id);
                }
                row.version = version;
                row.number = answer.number.unwrap_or(row.number);
                row.base = queued.sent.clone();
                self.tables.put_row(&row)?;
                self.tables
                    .set_row_key(&row.entity, &row.id, queued.key_id.as_deref())
            }
            (AnswerKind::Stale, Some(version)) => {
                let payload = answer.payload.as_deref().unwrap_or_default();
                let key_id = answer.key_id.as_deref();
                let theirs =
                    self.unsealed(keyring, (&row.entity, &row.id), version, key_id, payload)?;
                self.rebase(row, (version, answer.number, key_id), &theirs)
            }
            (AnswerKind::Gone, _) => self.gone(&row),
            (AnswerKind::Refused, _) => {
                self.refused(queued, &row, answer.code.as_deref().unwrap_or_default())
            }
            _ => Ok(()),
        }
    }

    /// Put this device's row on top of a newer version the service accepted from another.
    ///
    /// The two are merged field by field against the row both started from, and what the
    /// merge left of this device's edits is queued again, as a new change on the new version.
    /// A row this device deleted comes back as the other device left it, since an accepted
    /// edit stands over a deletion that was not. `accepted` is the newer version, its number
    /// when the service gave one, and the key it is sealed under.
    fn rebase(
        &self,
        mut row: Row,
        accepted: (u32, Option<u64>, Option<&str>),
        theirs: &Fields,
    ) -> Result<()> {
        let (version, number, key_id) = accepted;
        let dropped = self.drop_queued(&row.entity, &row.id)?;
        // What is left of the edits is still part of the thing the person did.
        let act = dropped.first().and_then(|change| change.act.as_deref());
        let key = (row.entity.as_str(), row.id.as_str());
        if row.deleted {
            self.notify("delete_conflict", key.0, key.1, json!({}))?;
            row.record = fields::write(theirs);
        } else {
            let base = row
                .base
                .as_deref()
                .and_then(fields::read)
                .unwrap_or_default();
            let (merged, conflicts) = fields::merge(&base, &Self::contents(&row), theirs);
            if !conflicts.is_empty() {
                self.notify(
                    "field_conflict",
                    key.0,
                    key.1,
                    json!({ "fields": conflicts }),
                )?;
            }
            if &merged != theirs {
                self.enqueue_for(act, key, SET_FIELDS, None)?;
            }
            row.record = fields::write(&merged);
        }
        row.deleted = false;
        row.base = Some(fields::write(theirs));
        row.version = version;
        row.number = number.unwrap_or(row.number);
        self.tables.put_row(&row)?;
        self.tables.set_row_key(&row.entity, &row.id, key_id)
    }

    /// A row the service no longer has: it goes from here too, and edits that were waiting
    /// for it are shown to the person, who may make the row again.
    fn gone(&self, row: &Row) -> Result<()> {
        let waiting = self.drop_queued(&row.entity, &row.id)?;
        if !waiting.is_empty() && !row.deleted {
            let detail = json!({ "mine": Self::contents(row) });
            self.notify("gone", &row.entity, &row.id, detail)?;
        }
        self.tables.remove_row(&row.entity, &row.id)
    }

    /// A change the service refused: what it did here is undone, and the person is told.
    fn refused(&self, queued: &Queued, row: &Row, code: &str) -> Result<()> {
        let detail = json!({ "code": code, "mine": Self::contents(row) });
        self.notify("refused", &row.entity, &row.id, detail)?;
        self.drop_queued(&row.entity, &row.id)?;
        match &row.base {
            Some(base) if !kinds::appended(&row.entity) => {
                let accepted = Row {
                    record: base.clone(),
                    deleted: false,
                    ..row.clone()
                };
                return self.tables.put_row(&accepted);
            }
            _ => self.tables.remove_row(&row.entity, &row.id)?,
        }
        self.tables.remove_entries(&row.id)?;
        // A lot the refused change would have opened goes with it, unless another
        // transaction put copies in the lot, which must stay counted.
        let waited = |change: &&Queued| change.needs.as_deref() == Some(queued.change_id.as_str());
        for dependent in self.tables.queue()?.iter().filter(waited) {
            if self.tables.named(&dependent.row_id)? {
                self.tables.release(dependent.position)?;
            } else {
                self.tables.dequeue(dependent.position)?;
                self.tables
                    .remove_row(&dependent.entity, &dependent.row_id)?;
            }
        }
        Ok(())
    }

    fn erase(&self) -> Result<()> {
        self.tables.wipe()?;
        self.tables.set_meta(STATE, ERASED)
    }

    /// Apply what the service holds up to a number, all of it or none.
    pub fn checkpoint(&self, keyring: &Keyring, pulled: &Pulled) -> Result<()> {
        match pulled.kind {
            PullKind::Erased => return self.erase(),
            PullKind::Resync => return self.tables.set_meta(STATE, DOWNLOAD),
            PullKind::Changes | PullKind::Snapshot => {}
        }
        let queue = self.tables.queue()?;
        let on_their_way = queue.iter().filter(|change| change.sent.is_some()).count();
        if on_their_way > 0 {
            let params = [("count", on_their_way.into())];
            return Err(problem(Code::SyncQueueNotEmpty, &params));
        }
        let whole = pulled.kind == PullKind::Snapshot;
        let applied = standing(self.tables)?.applied;
        if whole {
            self.forget(&queue, pulled)?;
        } else if pulled.number < applied {
            return Ok(());
        }
        let mut touched = BTreeSet::new();
        for change in pulled
            .changes
            .iter()
            .filter(|change| whole || change.number > applied)
        {
            self.accept(keyring, change, !whole, &mut touched)?;
        }
        if whole {
            self.replay_ledger()?;
            self.tables.set_meta(STATE, "")?;
        }
        for holding in &touched {
            let quantity = self.tables.quantity(holding)?;
            if quantity < 0 {
                self.notify(
                    "negative_quantity",
                    HOLDINGS,
                    holding,
                    json!({ "quantity": quantity }),
                )?;
            }
        }
        self.tables.set_meta(APPLIED, &pulled.number.to_string())
    }

    /// Before a whole download: drop every row but the ones with changes still waiting, and
    /// everything that was derived from the rows.
    fn forget(&self, queue: &[Queued], pulled: &Pulled) -> Result<()> {
        let key = |entity: &'_ str, id: &'_ str| (entity.to_owned(), id.to_owned());
        let waiting: BTreeSet<_> = queue
            .iter()
            .map(|change| key(&change.entity, &change.row_id))
            .collect();
        let held: BTreeSet<_> = pulled
            .changes
            .iter()
            .map(|change| key(&change.entity, &change.row_id))
            .collect();
        for row in self.tables.every_row()? {
            let key = key(&row.entity, &row.id);
            if !waiting.contains(&key) {
                self.tables.remove_row(&row.entity, &row.id)?;
            } else if row.version > 0 && !held.contains(&key) {
                self.gone(&row)?;
            }
        }
        self.tables.clear_derived()
    }

    /// After a whole download: count again the transactions that were made here and are
    /// still waiting.
    fn replay_ledger(&self) -> Result<()> {
        for row in self
            .tables
            .rows(LEDGER)?
            .iter()
            .filter(|row| row.version == 0)
        {
            let waiting = self.tables.queued_for(LEDGER, &row.id)?;
            let entries = fields::entries(&Self::contents(row));
            if let (Some(queued), Some(entries)) = (waiting.first(), entries) {
                self.keep_entries(&row.id, &queued.operation, &entries)?;
            }
        }
        Ok(())
    }

    /// Apply one accepted change.
    fn accept(
        &self,
        keyring: &Keyring,
        change: &AcceptedChange,
        live: bool,
        touched: &mut BTreeSet<String>,
    ) -> Result<()> {
        if change.protocol_version > PROTOCOL {
            let params = [
                ("what", "protocol".into()),
                ("name", change.protocol_version.into()),
            ];
            return Err(problem(Code::UpdateRequired, &params));
        }
        let (entity, id) = (change.entity.as_str(), change.row_id.as_str());
        let local = self.tables.row(entity, id)?;
        if change.operation == DELETE {
            return local.map_or(Ok(()), |row| self.gone(&row));
        }
        let payload = change.payload.as_deref().unwrap_or_default();
        let theirs = self.unsealed(
            keyring,
            (entity, id),
            change.version,
            change.key_id.as_deref(),
            payload,
        )?;
        let accepted = Row {
            version: change.version,
            number: change.number,
            base: Some(fields::write(&theirs)),
            ..Self::new_row(entity, id, &theirs)
        };
        let key_id = change.key_id.as_deref();
        let keep = |row: &Row| {
            self.tables.put_row(row)?;
            self.tables.set_row_key(entity, id, key_id)
        };
        if !kinds::appended(entity) {
            return match local {
                Some(row) if row.version >= change.version => Ok(()),
                Some(row) if !self.tables.queued_for(entity, id)?.is_empty() => {
                    self.rebase(row, (change.version, Some(change.number), key_id), &theirs)
                }
                _ => keep(&accepted),
            };
        }
        match local {
            // The same row was made here and not yet sent. The accepted one stands, as it
            // would if the service had been asked.
            Some(row) if row.version == 0 => {
                if let Some(queued) = self.tables.queued_for(entity, id)?.first() {
                    self.refused(queued, &row, Code::SyncRowExists.as_str())?;
                }
                keep(&accepted)?;
            }
            Some(_) => {}
            None => keep(&accepted)?,
        }
        self.derive(change, &theirs, live, touched)
    }

    /// Keep what an accepted appended row means: a transaction's entries, or a list's
    /// current version.
    fn derive(
        &self,
        change: &AcceptedChange,
        contents: &Fields,
        live: bool,
        touched: &mut BTreeSet<String>,
    ) -> Result<()> {
        let id = change.row_id.as_str();
        if let (LEDGER, Some(entries)) = (change.entity.as_str(), fields::entries(contents)) {
            self.keep_entries(id, &change.operation, &entries)?;
            touched.extend(entries.into_iter().map(|(holding, _)| holding));
        }
        let list = contents.get("list_id").and_then(Value::as_str);
        if let (LIST_VERSIONS, Some(list)) = (change.entity.as_str(), list) {
            let head = self.tables.head(list)?;
            if head
                .as_ref()
                .is_none_or(|(_, number)| *number < change.number)
            {
                // A version saved from an older one than the current, while both devices
                // were apart, takes the current one's place, and both devices say so.
                let parent = contents.get("parent_version").and_then(Value::as_str);
                let displaced =
                    head.filter(|(current, _)| live && current != id && parent != Some(current));
                if let Some((current, _)) = displaced {
                    let detail = json!({ "list_id": list, "by": id });
                    self.notify("superseded", LIST_VERSIONS, &current, detail)?;
                }
                self.tables.set_head(list, id, change.number)?;
            }
        }
        Ok(())
    }

    /// Queue every accepted row this device can send again, and that is not sealed under the
    /// space's current key, to be sent again under it: how many were queued, and every other
    /// key an accepted row is still sealed under.
    ///
    /// A versioned row is sent whole as a new version. An appended row is written once, so
    /// it keeps its key, and a row with a change already waiting is sealed under the current
    /// key when that change is sent. A row this device accepted before it kept keys may be
    /// under any of the space's other keys, so it holds them all.
    pub fn reseal(&self, keyring: &Keyring) -> Result<(u32, Vec<String>)> {
        let current = keyring.current.as_str();
        let others = keyring.keys.iter().map(|key| key.key_id.as_str());
        let others: Vec<&str> = others.filter(|key| *key != current).collect();
        let (mut queued, mut held) = (0, BTreeSet::new());
        for row in self.tables.every_row()? {
            let sealed = row.version > 0 && !keyring.readable.contains(&row.entity);
            let key = self.tables.row_key(&row.entity, &row.id)?;
            if sealed && key.as_deref() != Some(current) {
                match key {
                    Some(key) => drop(held.insert(key)),
                    None => held.extend(others.iter().map(|key| (*key).to_owned())),
                }
                let waiting = !self.tables.queued_for(&row.entity, &row.id)?.is_empty();
                if !kinds::appended(&row.entity) && !waiting {
                    self.enqueue((&row.entity, &row.id), SET_FIELDS, None)?;
                    queued += 1;
                }
            }
        }
        for change in self.tables.queue()? {
            held.extend(change.key_id.filter(|key| key != current));
        }
        Ok((queued, held.into_iter().collect()))
    }

    // The check after a round, and what a host reads.

    /// The digest of every entity's accepted rows.
    pub fn digests(&self) -> Result<Vec<EntityDigest>> {
        let rows = self.tables.every_row()?;
        let accepted: Vec<&Row> = rows.iter().filter(|row| row.version > 0).collect();
        let digests = accepted.chunk_by(|one, other| one.entity == other.entity);
        let digest = |rows: &[&Row]| {
            digest(
                &rows[0].entity,
                rows.iter().map(|row| (row.id.as_str(), row.version)),
            )
        };
        Ok(digests.map(digest).collect())
    }

    /// Hold this device's digests against the service's. When they differ, the device must
    /// download the space again, and the queue is given as a document for the person to keep.
    pub fn verify(&self, theirs: &[EntityDigest]) -> Result<(Vec<EntityDigest>, Option<String>)> {
        let ours = self.digests()?;
        let held = |digests: &[EntityDigest]| {
            let mut held: Vec<EntityDigest> = digests
                .iter()
                .filter(|digest| digest.count > 0)
                .cloned()
                .collect();
            held.sort_by(|one, other| one.entity.cmp(&other.entity));
            held
        };
        if held(&ours) == held(theirs) {
            return Ok((ours, None));
        }
        self.tables.set_meta(STATE, DOWNLOAD)?;
        self.notify("resynced", "", "", json!({}))?;
        let mut unsent = Vec::new();
        for queued in self.tables.queue()? {
            let row = self.tables.row(&queued.entity, &queued.row_id)?;
            unsent.push(json!({
                "change_id": queued.change_id,
                "entity": queued.entity,
                "row_id": queued.row_id,
                "operation": queued.operation,
                "record": row.map(|row| Value::Object(Self::contents(&row))),
            }));
        }
        Ok((ours, Some(Value::Array(unsent).to_string())))
    }

    /// The rows of an entity as the device shows them.
    pub fn rows(&self, entity: &str) -> Result<Vec<Record>> {
        let queue = self.tables.queue()?;
        let waiting: Vec<&str> = queue
            .iter()
            .filter(|change| change.entity == entity)
            .map(|change| change.row_id.as_str())
            .collect();
        let rows = self.tables.rows(entity)?;
        let list = |row: &Row| {
            Self::contents(row)
                .get("list_id")?
                .as_str()
                .map(str::to_owned)
        };
        // A list stands at the version saved here last and not yet accepted, and
        // otherwise at the one the service accepted last.
        let mut saved_here = BTreeMap::new();
        for id in waiting.iter().filter(|_| entity == LIST_VERSIONS) {
            let saved = rows.iter().find(|row| row.id == *id).and_then(list);
            saved_here.extend(saved.map(|list| (list, *id)));
        }
        let mut records = Vec::new();
        for row in rows.iter().filter(|row| !row.deleted) {
            let quantity = match entity {
                HOLDINGS => Some(self.tables.quantity(&row.id)?),
                _ => None,
            };
            let current = match list(row).filter(|_| entity == LIST_VERSIONS) {
                Some(list) => {
                    let accepted = self.tables.head(&list)?.map(|(version, _)| version);
                    let stands_at = saved_here
                        .get(&list)
                        .map(|id| (*id).to_owned())
                        .or(accepted);
                    Some(stands_at.as_deref() == Some(row.id.as_str()))
                }
                None => None,
            };
            records.push(Record {
                id: row.id.clone(),
                version: row.version,
                record: row.record.clone(),
                quantity,
                current,
                pending: waiting.contains(&row.id.as_str()),
            });
        }
        Ok(records)
    }
}

/// Everything waiting to be shown to the person.
pub(crate) fn notices(tables: &Tables) -> Result<Vec<Notice>> {
    let notice = |notice: riffle_core_store::Notice| Notice {
        id: notice.id,
        kind: notice.kind,
        entity: notice.entity,
        row_id: notice.row_id,
        detail: notice.detail,
    };
    Ok(tables.notices()?.into_iter().map(notice).collect())
}
