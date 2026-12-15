//! The server half of sync.
//!
//! A device applies what a person does to its own database first and sends each change
//! later: a named operation on one row, with the version of the row it was made on and the
//! whole row as it will stand, sealed so that only the person's devices can read it. This
//! crate orders a space's changes, checks versions, and keeps the log a device catches up
//! from. It never merges and never reads a sealed row: where two devices changed one row,
//! the one whose change arrived second is answered with the row as it stands, and merges.
//!
//! It is not an area. A change to a list belongs to the lists area and a change to a lot
//! to the collection, and each is applied in that area's own transaction, with that area's
//! rows and its log row committed together. What the areas share is the space's sequence:
//! every change takes the space's next number under a lock on the space, whichever area it
//! belongs to. An area that syncs implements [`Synced`] and calls `kernel.install_changes()`
//! in its migrations; the contract with the device is the core's, in
//! `core/contracts/sync/`.
//!
//! An area may let others read some of its synced rows, as a public list is, so row-level
//! security alone would show one space another's rows. Every statement here names the space
//! it acts for.
//!
//! Each accepted change writes an event into its area's outbox in the same transaction,
//! carrying the row's fields when the service may read them and what its area adds about it,
//! so that another area that keeps a copy of a readable row, as search does of a public list
//! and the names in it, hears of it. A space is held to a quota of the bytes its rows stand
//! on. When a person stops letting the service read a kind of row, the plain copies are
//! erased and the devices seal those rows again.

#![forbid(unsafe_code)]

mod routes;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use riffle_core_api::saturate;
use riffle_core_api::{AcceptedChange, Answer, AnswerKind, Change, PullKind, Pulled};
use riffle_core_sync::digest;
use riffle_service_channel::Channel;
use riffle_service_kernel::{
    Actor, CONSENT_REVOKED, Database, Problem, Result, SpaceId, UserId, Wired, db,
};
use riffle_service_outbox::{Consumer, Event};
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgConnection};
use time::{Duration, OffsetDateTime};

pub use routes::{Digests, Pushed, Sent};

/// The SQL that defines the space's sequence and `kernel.install_changes()`.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// The version of the contract with devices that this service speaks.
pub const PROTOCOL: u32 = 1;

/// How long a deletion is kept for a device that was away to learn of it.
pub const TOMBSTONES_KEPT: Duration = Duration::days(90);

/// The most changes one request may send, and the largest row one may carry.
pub const MOST_CHANGES: usize = 100;
pub const MOST_PAYLOAD: usize = 1 << 20;

/// The most bytes of payload a space's rows may stand on, until the binary sets another
/// number. ADR 0044 asks for a quota and gives no number: one gibibyte is a guess, kept here.
pub const SPACE_QUOTA: u64 = 1 << 30;

/// The refusal of a change that would take its space past the quota.
pub const SPACE_FULL: &str = "sync.space_full";

/// The kind of event an accepted change writes into its area's outbox. Its payload names the
/// entity and the row, with the row's `fields` when the service may read them and `null`
/// when it may not, or the row is gone, and `about` it what its area adds ([`Synced::about`]).
pub const ROW_CHANGED: &str = "sync.row_changed";

/// The area that keeps what a person agreed to, and the kind of event it writes when they
/// take an agreement back.
const ACCOUNTS: &str = "accounts";

/// The consent that lets the service read an entity's rows, before the entity's name.
const SERVER_READABLE: &str = "server_readable:";

use kinds::{CREATE, DELETE};
/// The kinds of row the core syncs and the operations each takes, which the service reads
/// as the device does: a versioned row is made by `create` and removed by `delete`, and an
/// appended one is written once and never changed.
pub use riffle_core_sync::kinds;

/// Where a row being written stands: its space, whose it is, and the version and number
/// the change gave it.
pub struct Placed<'a> {
    pub space: SpaceId,
    pub user: UserId,
    pub entity: &'a str,
    pub row_id: &'a str,
    pub version: i32,
    pub number: i64,
}

/// An area whose rows sync.
#[async_trait]
pub trait Synced: Send + Sync {
    /// The area's name, which is also its schema's.
    fn area(&self) -> &'static str;

    /// The kinds of row the area holds. Each has a table of its name.
    fn entities(&self) -> &'static [&'static str];

    /// The area's database, as its runtime role.
    fn database(&self) -> &Database;

    /// Write a row the service may read into the entity's table, where no row of its id
    /// stands: its columns, and whatever the area keeps beside them. A row that is not in the
    /// entity's shape is refused with a code, and nothing of the change is kept.
    async fn write_readable(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        columns(tx, placed, fields).await
    }

    /// What the event of a readable row's change tells the areas that follow it beyond the
    /// row's fields, read in the transaction that kept the row: nothing, unless the area says.
    async fn about(
        &self,
        _tx: &mut PgConnection,
        _placed: &Placed<'_>,
        _fields: &Value,
    ) -> Result<Option<Value>> {
        Ok(None)
    }
}

/// Whether a readable row was kept, or the code it was refused with.
pub type Refusal = std::result::Result<(), &'static str>;

/// The refusal of a readable row that is not in its entity's shape.
pub const ROW_MALFORMED: &str = "sync.row_malformed";

/// Whether a user lets the service read the rows of an entity, which is the consent
/// `server_readable:<entity>`. Without it, only sealed rows of the entity are kept.
#[async_trait]
pub trait Consents: Send + Sync {
    async fn readable(&self, user: UserId, entity: &str) -> Result<bool>;
}

/// Who besides a space's owner may sync it: the staff of the store a business space is.
#[async_trait]
pub trait Members: Send + Sync {
    async fn member(&self, user: UserId, space: SpaceId) -> Result<bool>;
}

/// Write a readable row's columns into the entity's table from its fields, ignoring fields
/// the table has no column for. A field of the wrong type, or a required one missing, is a
/// row not in the entity's shape.
pub async fn columns(
    tx: &mut PgConnection,
    placed: &Placed<'_>,
    fields: &Value,
) -> Result<Refusal> {
    let table = placed.entity;
    let written = sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO {table} SELECT * FROM jsonb_populate_record(NULL::{table}, $1::jsonb || \
         jsonb_build_object('space_id', $2::uuid, 'row_id', $3::text, 'version', $4::integer, \
         'number', $5::bigint, 'updated_at', now(), 'key_id', NULL, 'ciphertext', NULL))"
    )))
    .bind(fields)
    .bind(placed.space.0)
    .bind(placed.row_id)
    .bind(placed.version)
    .bind(placed.number)
    .execute(tx)
    .await;
    match written {
        Ok(_) => Ok(Ok(())),
        Err(sqlx::Error::Database(error)) if malformed(error.code().as_deref()) => {
            Ok(Err(ROW_MALFORMED))
        }
        Err(error) => Err(error.into()),
    }
}

/// Whether a database error says a row was not in its table's shape: a check or a required
/// column failed, or a value was of the wrong type.
pub fn malformed(code: Option<&str>) -> bool {
    matches!(
        code,
        Some("23502" | "23514" | "22P02" | "22007" | "22008" | "22003" | "22023")
    )
}

/// The server half of sync, as the binary holds it.
#[derive(Clone)]
pub struct Changes {
    inner: Arc<Inner>,
}

struct Inner {
    relay: Database,
    channel: Option<Channel>,
    minimum_client: RwLock<Vec<u32>>,
    quota: AtomicU64,
    synced: Wired<dyn Synced>,
    consents: Wired<dyn Consents>,
    members: Wired<dyn Members>,
}

/// A dotted version as numbers, so that 1.10 comes after 1.9.
fn dotted(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

fn answer(change: &Change, kind: AnswerKind) -> Answer {
    Answer {
        change_id: change.change_id.clone(),
        kind,
        number: None,
        version: None,
        key_id: None,
        payload: None,
        code: None,
    }
}

fn refused(change: &Change, code: &str) -> Answer {
    Answer {
        code: Some(code.to_owned()),
        ..answer(change, AnswerKind::Refused)
    }
}

/// Where a space stands.
#[derive(sqlx::FromRow)]
struct Standing {
    number: i64,
    forgotten: i64,
    erased: bool,
    bytes: i64,
}

async fn standing(tx: &mut PgConnection, hold: bool) -> Result<Standing> {
    let statement = if hold {
        "SELECT number, forgotten, erased, bytes FROM changes.hold()"
    } else {
        "SELECT number, forgotten, erased, bytes FROM changes.standing()"
    };
    Ok(sqlx::query_as(statement).fetch_one(tx).await?)
}

/// The row a change names, as the service holds it: its version and number, the bytes of
/// the payload it stands on, and whether only its place is kept, its plain copy erased.
#[derive(sqlx::FromRow)]
struct Held {
    version: i32,
    number: i64,
    bytes: i64,
    unsealed: bool,
}

/// Write the event of a row's change into the outbox of the area whose transaction this is:
/// its fields and what the area says about it when the service may read it, and neither
/// when it may not.
pub async fn row_changed(
    tx: &mut PgConnection,
    space: SpaceId,
    entity: &str,
    row_id: &str,
    readable: Option<&(Value, Option<Value>)>,
) -> Result<()> {
    let (fields, about) = match readable {
        Some((fields, about)) => (Some(fields), about.as_ref()),
        None => (None, None),
    };
    let payload = json!({ "entity": entity, "row_id": row_id, "fields": fields, "about": about });
    riffle_service_outbox::publish(tx, ROW_CHANGED, Some(UserId(space.0)), &payload).await?;
    Ok(())
}

impl Changes {
    /// The server half of sync over a database, refusing writes from clients older than
    /// `minimum_client` when one is given. With no channel, the live stream is refused.
    pub fn new(
        database: &db::Settings,
        minimum_client: Option<&str>,
        channel: Option<Channel>,
    ) -> std::result::Result<Self, String> {
        let relay = Database::connect(database, db::RELAY)
            .map_err(|error| format!("{}: {error}", db::RELAY))?;
        Ok(Self {
            inner: Arc::new(Inner {
                relay,
                channel,
                minimum_client: RwLock::new(minimum_client.map(dotted).unwrap_or_default()),
                quota: AtomicU64::new(SPACE_QUOTA),
                synced: Wired::new(),
                consents: Wired::new(),
                members: Wired::new(),
            }),
        })
    }

    /// Hand over the areas whose rows sync, what answers whether a user lets the service read
    /// a kind of row, and what answers who besides its owner may sync a space. The binary
    /// calls this once.
    pub fn wire(
        &self,
        areas: &[Arc<dyn Synced>],
        consents: Arc<dyn Consents>,
        members: Arc<dyn Members>,
    ) {
        self.inner.synced.set(areas);
        self.inner.consents.set(&[consents]);
        self.inner.members.set(&[members]);
    }

    /// Whether a user may sync a space: it is their own, or they are let into it. Unwired,
    /// only its owner may.
    async fn may_sync(&self, user: &Actor, space: SpaceId) -> Result<bool> {
        if user.space == space {
            return Ok(true);
        }
        match self.inner.members.get().first() {
            Some(members) => members.member(user.user, space).await,
            None => Ok(false),
        }
    }

    /// Whether a user lets the service read an entity's rows. Unwired, nobody does.
    async fn readable(&self, user: UserId, entity: &str) -> Result<bool> {
        match self.inner.consents.get().first() {
            Some(consents) => consents.readable(user, entity).await,
            None => Ok(false),
        }
    }

    /// Refuse writes from clients older than a version from now on.
    pub fn require_client(&self, minimum: &str) {
        *self
            .inner
            .minimum_client
            .write()
            .expect("no writer panics while holding the setting") = dotted(minimum);
    }

    /// Hold every space to a quota of bytes from now on, in place of [`SPACE_QUOTA`].
    pub fn hold_spaces_to(&self, bytes: u64) {
        self.inner.quota.store(bytes, Ordering::Relaxed);
    }

    fn quota(&self) -> i64 {
        i64::try_from(self.inner.quota.load(Ordering::Relaxed)).unwrap_or(i64::MAX)
    }

    fn too_old(&self, client: &str) -> bool {
        let minimum = self
            .inner
            .minimum_client
            .read()
            .expect("no writer panics while holding the setting");
        dotted(client) < *minimum
    }

    /// The area an entity belongs to, and whether its rows are appended.
    fn holder(&self, entity: &str) -> Option<(Arc<dyn Synced>, bool)> {
        let area = self
            .inner
            .synced
            .get()
            .into_iter()
            .find(|area| area.entities().contains(&entity))?;
        Some((area, kinds::appended(entity)))
    }

    /// Whether the account that owned a space was erased.
    pub async fn erased(&self, space: SpaceId) -> Result<bool> {
        Ok(sqlx::query_scalar("SELECT changes.erased($1)")
            .bind(space.0)
            .fetch_one(self.inner.relay.pool())
            .await?)
    }

    /// Check the shape of what a device sent before any of it is applied.
    fn check(&self, space: SpaceId, changes: &[Change]) -> Result<()> {
        let malformed = |field: &str| {
            Problem::invalid(
                "sync.change_malformed",
                "A change is not in the form the contract gives.",
            )
            .with("field", field)
        };
        if changes.len() > MOST_CHANGES {
            return Err(malformed("changes").with("most", MOST_CHANGES as u64));
        }
        for change in changes {
            let Some((_, appended)) = self.holder(&change.entity) else {
                return Err(Problem::invalid(
                    "sync.entity_unknown",
                    "The service keeps no rows of this kind.",
                )
                .with("entity", change.entity.clone()));
            };
            let checks = [
                ("space_id", change.space_id != space.to_string()),
                (
                    "change_id",
                    change.change_id.is_empty() || change.change_id.len() > 64,
                ),
                (
                    "row_id",
                    change.row_id.is_empty() || change.row_id.len() > 200,
                ),
                (
                    "operation",
                    change.operation.is_empty() || change.operation.len() > 40,
                ),
                ("base_version", appended && change.base_version.is_some()),
                ("protocol_version", change.protocol_version > PROTOCOL),
                (
                    "payload",
                    change
                        .payload
                        .as_ref()
                        .is_some_and(|payload| payload.len() > MOST_PAYLOAD),
                ),
                (
                    "payload",
                    change.operation != DELETE && change.payload.is_none(),
                ),
            ];
            if let Some((field, _)) = checks.iter().find(|(_, wrong)| *wrong) {
                return Err(malformed(field));
            }
        }
        Ok(())
    }

    /// Apply changes in order, each in its own transaction, and answer each.
    pub async fn push(
        &self,
        actor: &Actor,
        space: SpaceId,
        changes: &[Change],
    ) -> Result<Vec<Answer>> {
        self.check(space, changes)?;
        let mut answers = Vec::with_capacity(changes.len());
        for change in changes {
            answers.push(if self.too_old(&change.client_version) {
                answer(change, AnswerKind::UpdateRequired)
            } else {
                self.apply(actor, space, change).await?
            });
        }
        Ok(answers)
    }

    async fn apply(&self, actor: &Actor, space: SpaceId, change: &Change) -> Result<Answer> {
        let (area, appended) = self.holder(&change.entity).ok_or_else(Problem::not_found)?;
        let table = change.entity.as_str();
        let mut tx = area.database().acting(actor.user, space).await?;
        let standing = standing(&mut tx, true).await?;
        if standing.erased {
            return Ok(answer(change, AnswerKind::Erased));
        }

        let first: Option<(i64, i32)> = sqlx::query_as(
            "SELECT number, version FROM change_log WHERE space_id = $1 AND change_id = $2",
        )
        .bind(space.0)
        .bind(&change.change_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((number, version)) = first {
            return Ok(Answer {
                number: Some(saturate(number)),
                version: Some(saturate(version)),
                ..answer(change, AnswerKind::Accepted)
            });
        }
        let used: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM consumed WHERE space_id = $1 AND holding_id = ANY($2))",
        )
        .bind(space.0)
        .bind(&change.consumes)
        .fetch_one(&mut *tx)
        .await?;
        if used {
            return Ok(refused(change, "sync.lot_consumed"));
        }
        let deleted: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM tombstones WHERE space_id = $1 AND entity = $2 AND row_id = $3)",
        )
        .bind(space.0)
        .bind(table)
        .bind(&change.row_id)
        .fetch_one(&mut *tx)
        .await?;
        if deleted {
            return Ok(answer(change, AnswerKind::Gone));
        }
        let held: Option<Held> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT r.version, r.number, coalesce(octet_length(c.payload), 0)::bigint AS bytes, \
                    false AS unsealed \
             FROM {table} r LEFT JOIN change_log c ON c.space_id = r.space_id AND c.number = r.number \
             WHERE r.space_id = $1 AND r.row_id = $2 \
             UNION ALL \
             SELECT version, number, 0, true FROM unsealed \
             WHERE space_id = $1 AND entity = $3 AND row_id = $2"
        )))
        .bind(space.0)
        .bind(&change.row_id)
        .bind(table)
        .fetch_optional(&mut *tx)
        .await?;
        let version = match (change.base_version, &held) {
            // The service has nothing left of the row to merge with, so the first device to
            // seal it again is taken at its word.
            (_, Some(held)) if held.unsealed => held.version + 1,
            (None, Some(_)) => return Ok(refused(change, "sync.row_exists")),
            (None, None) => 1,
            (Some(0), None) if change.operation == CREATE && !appended => 1,
            (Some(_), None) => return Ok(answer(change, AnswerKind::Gone)),
            (Some(base), Some(held)) if saturate::<i32, u32>(held.version) != base => {
                let (key_id, payload): (Option<String>, Option<String>) = sqlx::query_as(
                    "SELECT key_id, payload FROM change_log WHERE space_id = $1 AND number = $2",
                )
                .bind(space.0)
                .bind(held.number)
                .fetch_one(&mut *tx)
                .await?;
                return Ok(Answer {
                    number: Some(saturate(held.number)),
                    version: Some(saturate(held.version)),
                    key_id,
                    payload,
                    ..answer(change, AnswerKind::Stale)
                });
            }
            (Some(_), Some(held)) => held.version + 1,
        };
        let bytes: i64 = saturate(change.payload.as_ref().map_or(0, String::len));
        let grown = bytes - held.as_ref().map_or(0, |held| held.bytes);
        if grown > 0 && standing.bytes + grown > self.quota() {
            return Ok(refused(change, SPACE_FULL));
        }

        let number: i64 = sqlx::query_scalar("SELECT changes.advance()")
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query("SELECT changes.store($1)")
            .bind(grown)
            .execute(&mut *tx)
            .await?;
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE space_id = $1 AND row_id = $2"
        )))
        .bind(space.0)
        .bind(&change.row_id)
        .execute(&mut *tx)
        .await?;
        if held.as_ref().is_some_and(|held| held.unsealed) {
            sqlx::query("DELETE FROM unsealed WHERE space_id = $1 AND entity = $2 AND row_id = $3")
                .bind(space.0)
                .bind(table)
                .bind(&change.row_id)
                .execute(&mut *tx)
                .await?;
        }
        let readable = if change.operation == DELETE {
            sqlx::query(
                "INSERT INTO tombstones (space_id, entity, row_id, number) VALUES ($1, $2, $3, $4)",
            )
            .bind(space.0)
            .bind(table)
            .bind(&change.row_id)
            .bind(number)
            .execute(&mut *tx)
            .await?;
            None
        } else if let Some(key_id) = &change.key_id {
            sqlx::query(AssertSqlSafe(format!(
                "INSERT INTO {table} (space_id, row_id, version, number, updated_at, key_id, ciphertext) \
                 VALUES ($1, $2, $3, $4, now(), $5, $6)"
            )))
            .bind(space.0)
            .bind(&change.row_id)
            .bind(version)
            .bind(number)
            .bind(key_id)
            .bind(&change.payload)
            .execute(&mut *tx)
            .await?;
            None
        } else {
            let fields: Option<Value> = change
                .payload
                .as_deref()
                .and_then(|payload| serde_json::from_str(payload).ok())
                .filter(Value::is_object);
            let Some(fields) = fields else {
                return Ok(refused(change, ROW_MALFORMED));
            };
            // The space's owner decides what the service may read of it, whoever edits it.
            if !self.readable(UserId(space.0), table).await? {
                return Ok(refused(change, "sync.not_readable"));
            }
            let placed = Placed {
                space,
                user: actor.user,
                entity: table,
                row_id: &change.row_id,
                version,
                number,
            };
            if let Err(code) = area.write_readable(&mut tx, &placed, &fields).await? {
                return Ok(refused(change, code));
            }
            let about = area.about(&mut tx, &placed, &fields).await?;
            Some((fields, about))
        };
        sqlx::query(
            "INSERT INTO change_log (space_id, number, change_id, entity, row_id, base_version, version, \
             operation, key_id, payload, protocol_version, client_version, core_version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(space.0)
        .bind(number)
        .bind(&change.change_id)
        .bind(table)
        .bind(&change.row_id)
        .bind(change.base_version.map(saturate::<u32, i32>))
        .bind(version)
        .bind(&change.operation)
        .bind(&change.key_id)
        .bind(&change.payload)
        .bind(saturate::<u32, i32>(change.protocol_version))
        .bind(&change.client_version)
        .bind(&change.core_version)
        .execute(&mut *tx)
        .await?;
        for lot in &change.consumes {
            sqlx::query("INSERT INTO consumed (space_id, holding_id, number) VALUES ($1, $2, $3)")
                .bind(space.0)
                .bind(lot)
                .bind(number)
                .execute(&mut *tx)
                .await?;
        }
        row_changed(&mut tx, space, table, &change.row_id, readable.as_ref()).await?;
        riffle_service_channel::publish(&mut tx, &topic(space), number).await?;
        tx.commit().await?;
        Ok(Answer {
            number: Some(saturate(number)),
            version: Some(saturate(version)),
            ..answer(change, AnswerKind::Accepted)
        })
    }

    /// Every accepted change after a number, or word that the device must download the space
    /// again, or that the account is gone.
    pub async fn pull(&self, actor: &Actor, space: SpaceId, after: u64) -> Result<Pulled> {
        self.read(actor, space, Some(after)).await
    }

    /// Every row of a space as it stands.
    pub async fn snapshot(&self, actor: &Actor, space: SpaceId) -> Result<Pulled> {
        self.read(actor, space, None).await
    }

    async fn read(&self, actor: &Actor, space: SpaceId, after: Option<u64>) -> Result<Pulled> {
        let pulled = |kind, number: i64, changes| Pulled {
            kind,
            number: saturate(number),
            changes,
        };
        if self.erased(space).await? {
            return Ok(pulled(PullKind::Erased, 0, Vec::new()));
        }
        let mut found = Vec::new();
        let mut at = None;
        for area in self.inner.synced.get() {
            let mut tx = area.database().acting(actor.user, space).await?;
            // Every area reads up to the number the first one found the space at, so a
            // change committed meanwhile is left for the next pull, whole.
            let standing = standing(&mut tx, false).await?;
            let number = *at.get_or_insert(standing.number);
            if let Some(after) = after
                && saturate::<u64, i64>(after) < standing.forgotten
            {
                return Ok(pulled(PullKind::Resync, number, Vec::new()));
            }
            let rows: Vec<Logged> = match after {
                Some(after) => {
                    sqlx::query_as(
                        "SELECT number, entity, row_id, version, operation, key_id, payload, protocol_version \
                         FROM change_log WHERE space_id = $1 AND number > $2 AND number <= $3",
                    )
                    .bind(space.0)
                    .bind(saturate::<u64, i64>(after))
                    .bind(number)
                    .fetch_all(&mut *tx)
                    .await?
                }
                None => {
                    let mut rows = Vec::new();
                    for name in area.entities() {
                        let held: Vec<Logged> = sqlx::query_as(AssertSqlSafe(format!(
                            "SELECT c.number, c.entity, c.row_id, c.version, c.operation, c.key_id, c.payload, \
                                    c.protocol_version \
                             FROM {name} r JOIN change_log c ON c.space_id = r.space_id AND c.number = r.number \
                             WHERE r.space_id = $1 AND r.number <= $2"
                        )))
                        .bind(space.0)
                        .bind(number)
                        .fetch_all(&mut *tx)
                        .await?;
                        rows.extend(held);
                    }
                    rows
                }
            };
            found.extend(rows.into_iter().map(Logged::accepted));
            tx.commit().await?;
        }
        found.sort_by_key(|change| change.number);
        let kind = if after.is_some() {
            PullKind::Changes
        } else {
            PullKind::Snapshot
        };
        Ok(pulled(kind, at.unwrap_or_default(), found))
    }

    /// The digest of each entity's rows and the number the space stands at, or nothing
    /// for a space that was erased.
    pub async fn digests(&self, actor: &Actor, space: SpaceId) -> Result<Option<Digests>> {
        if self.erased(space).await? {
            return Ok(None);
        }
        let mut entities = Vec::new();
        let mut at = None;
        for area in self.inner.synced.get() {
            let mut tx = area.database().acting(actor.user, space).await?;
            let number = *at.get_or_insert(standing(&mut tx, false).await?.number);
            for name in area.entities() {
                // In the order of the ids' bytes, as the contract's digest is taken.
                let rows: Vec<(String, i32)> = sqlx::query_as(AssertSqlSafe(format!(
                    "SELECT row_id, version FROM {name} WHERE space_id = $1 AND number <= $2 \
                     ORDER BY row_id COLLATE \"C\""
                )))
                .bind(space.0)
                .bind(number)
                .fetch_all(&mut *tx)
                .await?;
                if !rows.is_empty() {
                    let rows = rows
                        .iter()
                        .map(|(id, version)| (id.as_str(), saturate(*version)));
                    entities.push(digest(name, rows));
                }
            }
            tx.commit().await?;
        }
        entities.sort_by(|one, other| one.entity.cmp(&other.entity));
        Ok(Some(Digests {
            number: saturate(at.unwrap_or_default()),
            entities,
        }))
    }

    /// Stop keeping, in one space or in all, the changes a later change to the same row
    /// superseded before a time, and the deletions made before it; and say how many deletions
    /// were let go. A device that had not seen one of those changes must download its space
    /// again, as it must when it missed a deletion.
    pub async fn forget(&self, space: Option<SpaceId>, before: OffsetDateTime) -> Result<u64> {
        let mut forgotten = BTreeMap::<uuid::Uuid, i64>::new();
        let mut count = 0;
        for area in self.areas() {
            let mut tx = self.inner.relay.begin().await?;
            db::enter(&mut tx, area).await?;
            // Superseded changes go first, while each deletion still stands behind the changes
            // to its row.
            let superseded: Vec<(uuid::Uuid, i64)> = sqlx::query_as(
                "DELETE FROM change_log c WHERE ($1::uuid IS NULL OR space_id = $1) AND EXISTS ( \
                     SELECT FROM change_log later \
                     WHERE later.space_id = c.space_id AND later.entity = c.entity \
                         AND later.row_id = c.row_id AND later.number > c.number \
                         AND later.accepted_at < $2) \
                 RETURNING space_id, number",
            )
            .bind(space.map(|space| space.0))
            .bind(before)
            .fetch_all(&mut *tx)
            .await?;
            let deleted: Vec<(uuid::Uuid, i64)> = sqlx::query_as(
                "DELETE FROM tombstones WHERE ($1::uuid IS NULL OR space_id = $1) AND deleted_at < $2 \
                 RETURNING space_id, number",
            )
            .bind(space.map(|space| space.0))
            .bind(before)
            .fetch_all(&mut *tx)
            .await?;
            for (space_id, number) in &deleted {
                sqlx::query("DELETE FROM change_log WHERE space_id = $1 AND number = $2")
                    .bind(space_id)
                    .bind(number)
                    .execute(&mut *tx)
                    .await?;
            }
            count += deleted.len() as u64;
            for (space_id, number) in superseded.into_iter().chain(deleted) {
                let upto = forgotten.entry(space_id).or_default();
                *upto = (*upto).max(number);
            }
            tx.commit().await?;
        }
        for (space_id, upto) in forgotten {
            sqlx::query("SELECT changes.forget($1, $2)")
                .bind(space_id)
                .bind(upto)
                .execute(self.inner.relay.pool())
                .await?;
        }
        Ok(count)
    }

    /// Let go of the deletions, and the superseded changes, older than the time deletions
    /// are kept.
    pub async fn sweep(&self) -> Result<u64> {
        self.forget(None, OffsetDateTime::now_utc() - TOMBSTONES_KEPT)
            .await
    }

    /// Erase the plain copies of a kind of row in a person's space, once they no longer let
    /// the service read it: the rows, what their area read out of them, and the changes in the
    /// log that carried them. Each row's place is kept, so the change a device sends to seal
    /// it again is accepted, and a device that had not taken those changes downloads the space
    /// again. Doing it twice changes nothing.
    pub async fn unseal(&self, user: UserId, entity: &str) -> Result<()> {
        let Some((area, _)) = self.holder(entity) else {
            return Ok(());
        };
        // The person may have let the service read it again since.
        if self.readable(user, entity).await? {
            return Ok(());
        }
        let space = SpaceId::from(user);
        let mut tx = area.database().acting(user, space).await?;
        standing(&mut tx, true).await?;
        let erased: Vec<(String, i64)> = sqlx::query_as(AssertSqlSafe(format!(
            "WITH plain AS ( \
                 DELETE FROM {entity} WHERE space_id = $1 AND key_id IS NULL \
                 RETURNING row_id, version, number), \
             kept AS ( \
                 INSERT INTO unsealed (space_id, entity, row_id, version, number) \
                 SELECT $1, $2, row_id, version, number FROM plain) \
             SELECT p.row_id, coalesce(octet_length(c.payload), 0)::bigint \
             FROM plain p LEFT JOIN change_log c ON c.space_id = $1 AND c.number = p.number"
        )))
        .bind(space.0)
        .bind(entity)
        .fetch_all(&mut *tx)
        .await?;
        let forgotten: Option<i64> = sqlx::query_scalar(
            "WITH gone AS ( \
                 DELETE FROM change_log \
                 WHERE space_id = $1 AND entity = $2 AND key_id IS NULL AND payload IS NOT NULL \
                 RETURNING number) \
             SELECT max(number) FROM gone",
        )
        .bind(space.0)
        .bind(entity)
        .fetch_one(&mut *tx)
        .await?;
        let freed: i64 = erased.iter().map(|(_, bytes)| bytes).sum();
        sqlx::query("SELECT changes.store($1)")
            .bind(-freed)
            .execute(&mut *tx)
            .await?;
        if let Some(upto) = forgotten {
            sqlx::query("SELECT changes.let_go($1)")
                .bind(upto)
                .execute(&mut *tx)
                .await?;
        }
        for (row_id, _) in &erased {
            row_changed(&mut tx, space, entity, row_id, None).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    fn areas(&self) -> Vec<&'static str> {
        self.inner
            .synced
            .get()
            .iter()
            .map(|area| area.area())
            .collect()
    }
}

/// Erases what the service may no longer read when a person takes back the consent to read
/// a kind of their rows, as ADR 0054 asks.
#[async_trait]
impl Consumer for Changes {
    fn name(&self) -> &'static str {
        "changes.unseal"
    }

    async fn consume(&self, event: &Event) -> Result<()> {
        let entity = event.payload["purpose"]
            .as_str()
            .and_then(|purpose| purpose.strip_prefix(SERVER_READABLE));
        if let (true, Some(entity), Some(user)) =
            (event.is(ACCOUNTS, CONSENT_REVOKED), entity, event.user_id)
        {
            self.unseal(UserId(user), entity).await?;
        }
        Ok(())
    }
}

/// The topic a space's numbers are published on.
pub fn topic(space: SpaceId) -> String {
    format!("sync.{space}")
}

/// Erase a space's rows from the given tables of the area whose schema the transaction is
/// in, children before parents, then what sync holds of the space there, and mark the space
/// as erased, so a device that comes back is told. An area that syncs erases through this.
pub async fn erase(erasure: &mut PgConnection, space: SpaceId, tables: &[&str]) -> Result<()> {
    for table in tables
        .iter()
        .chain(&["change_log", "tombstones", "consumed", "unsealed"])
    {
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE space_id = $1"
        )))
        .bind(space.0)
        .execute(&mut *erasure)
        .await?;
    }
    sqlx::query("SELECT changes.erase()")
        .execute(&mut *erasure)
        .await?;
    Ok(())
}

/// One row of a change log.
#[derive(sqlx::FromRow)]
struct Logged {
    number: i64,
    entity: String,
    row_id: String,
    version: i32,
    operation: String,
    key_id: Option<String>,
    payload: Option<String>,
    protocol_version: i32,
}

impl Logged {
    fn accepted(self) -> AcceptedChange {
        AcceptedChange {
            number: saturate(self.number),
            entity: self.entity,
            row_id: self.row_id,
            version: saturate(self.version),
            operation: self.operation,
            key_id: self.key_id,
            payload: self.payload,
            protocol_version: saturate(self.protocol_version),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_client_version_is_told_from_an_earlier_one_by_its_numbers() {
        assert!(dotted("1.9.0") < dotted("1.10.0"));
        assert!(dotted("2.0") > dotted("1.99.99"));
    }
}
