//! The collection area: the lots a person holds, where they keep them, their binders, and
//! the books that count their copies, all synced from the person's devices.
//!
//! A lot holds as many copies as the lines of its transactions add up to, so a count is
//! never stored and never drifts. A readable transaction's lines are kept beside it, and one
//! whose lines all name an account must balance in copies. The service also matches the rows
//! of a file a person is importing against the catalog, and reports what matched; the
//! person's device makes the lots.

#![forbid(unsafe_code)]

mod imports;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use riffle_service_catalog::Catalog;
use riffle_service_changes::kinds::{HOLDINGS, LEDGER};
use riffle_service_changes::{Placed, Refusal, Synced, columns};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::InQuery;
use riffle_service_kernel::{Actor, Database, Result, SpaceId, UserData, UserId, db};
use riffle_service_limits::Limiter;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use imports::{Imported, Match, Matched, Report, ToImport};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "collection";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The refusal of a transaction whose lines all name an account and do not balance.
pub const UNBALANCED: &str = "collection.unbalanced";

/// The kinds of row the area syncs.
const ENTITIES: &[&str] = &[
    HOLDINGS,
    "locations",
    "binders",
    "binder_holdings",
    "ledger_accounts",
    LEDGER,
];

/// The collection area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Collection {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    catalog: Catalog,
}

impl Collection {
    /// The area over a database.
    pub fn new(database: &DatabaseSettings, catalog: Catalog) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner { db, catalog }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/collection`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(list_holdings))
            .routes(routes!(imports::match_rows))
            .with_state(self.clone())
    }

    /// Keep a readable transaction's lines, and refuse it when every line names an account
    /// and they do not balance in copies.
    async fn write_lines(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        let lines = fields
            .get("entries")
            .cloned()
            .unwrap_or(Value::Array(Vec::new()));
        let written = sqlx::query!(
            r#"WITH written AS (
                INSERT INTO ledger_entries (space_id, transaction_id, line, account_id, amount, currency, holding_id,
                    qty, unit_cost, cost_currency, acquired_on)
                SELECT $1, $2, line::smallint, account_id, amount, currency, holding_id, qty, unit_cost,
                    cost_currency, acquired_on
                FROM ROWS FROM (jsonb_to_recordset($3) AS (account_id text, amount numeric, currency text,
                    holding_id text, qty integer, unit_cost numeric, cost_currency text, acquired_on date))
                    WITH ORDINALITY AS l(account_id, amount, currency, holding_id, qty, unit_cost, cost_currency,
                    acquired_on, line)
                RETURNING account_id, qty
            )
            SELECT bool_and(account_id IS NOT NULL) AND coalesce(sum(qty), 0) <> 0 AS "unbalanced!"
            FROM written"#,
            placed.space.0,
            placed.row_id,
            lines
        )
        .fetch_one(tx)
        .await;
        match written {
            Ok(row) if row.unbalanced => Ok(Err(UNBALANCED)),
            Ok(_) => Ok(Ok(())),
            Err(sqlx::Error::Database(error))
                if riffle_service_changes::malformed(error.code().as_deref()) =>
            {
                Ok(Err(riffle_service_changes::ROW_MALFORMED))
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[async_trait]
impl Synced for Collection {
    fn area(&self) -> &'static str {
        AREA
    }

    fn entities(&self) -> &'static [&'static str] {
        ENTITIES
    }

    fn database(&self) -> &Database {
        &self.inner.db
    }

    async fn write_readable(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        let written = columns(tx, placed, fields).await?;
        if written.is_err() || placed.entity != LEDGER {
            return Ok(written);
        }
        self.write_lines(tx, placed, fields).await
    }
}

/// A readable lot and how many copies it holds.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Holding {
    pub holding_id: String,
    pub product_id: Option<String>,
    pub market: String,
    pub finish: Option<String>,
    pub condition: Option<String>,
    pub location_id: Option<String>,
    pub quantity: i64,
}

/// The user's readable lots that hold at least one copy. A sealed lot is the device's alone
/// to read, so it is not here.
#[utoipa::path(
    get,
    path = "/holdings",
    tag = "collection",
    params(PageRequest),
    responses((status = 200, body = Page<Holding>))
)]
async fn list_holdings(
    State(area): State<Collection>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<Holding>>> {
    let after: Option<String> = page.after()?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let held = sqlx::query_as!(
        Holding,
        r#"SELECT h.row_id AS holding_id, h.product_id, h.market AS "market!", h.finish, h.condition, h.location_id,
                  q.quantity AS "quantity!"
           FROM holdings h
           JOIN (SELECT holding_id, sum(qty)::bigint AS quantity FROM ledger_entries GROUP BY holding_id) q
             ON q.holding_id = h.row_id
           WHERE h.key_id IS NULL AND q.quantity > 0 AND ($1::text IS NULL OR h.row_id > $1)
           ORDER BY h.row_id LIMIT $2"#,
        after,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(held, page.size(), |held: &Holding| {
        held.holding_id.clone()
    })))
}

#[async_trait]
impl UserData for Collection {
    fn area(&self) -> &'static str {
        AREA
    }

    /// Every row the user's devices saved, sealed ones as their ciphertext, which only the
    /// user's own keys open.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'holdings', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]') FROM holdings r),
                'locations', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]') FROM locations r),
                'binders', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]') FROM binders r),
                'binder_holdings', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM binder_holdings r),
                'ledger_accounts', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM ledger_accounts r),
                'ledger_transactions', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id'
                    || jsonb_build_object('entries', (SELECT coalesce(jsonb_agg(to_jsonb(e) - 'space_id'
                        - 'transaction_id' ORDER BY line), '[]') FROM ledger_entries e WHERE e.transaction_id = r.row_id))
                    ORDER BY number), '[]') FROM ledger_transactions r)
            ) AS "exported!""#
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        let tables = [
            "ledger_entries",
            "ledger_transactions",
            "ledger_accounts",
            "binder_holdings",
            "binders",
            "locations",
            "holdings",
        ];
        riffle_service_changes::erase(erasure, SpaceId::from(user), &tables).await
    }
}
