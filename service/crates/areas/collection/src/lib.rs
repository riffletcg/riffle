//! The collection area: the lots a person holds, where they keep them, their binders, and
//! the books that count their copies, all synced from the person's devices.
//!
//! A lot holds as many copies as the lines of its transactions add up to, so a count is
//! never stored and never drifts. A readable transaction's lines are kept beside it, once the
//! core's ledger check finds it well formed and balanced in each currency it states. The
//! service also matches the rows of a file a person is importing against the catalog, and
//! reports what matched; the person's device makes the lots, and syncs the import and its
//! rows as it does every other kind.

#![forbid(unsafe_code)]

mod imports;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use riffle_core_api::{Code, LedgerTransaction};
use riffle_core_math::ledger;
use riffle_service_catalog::Catalog;
use riffle_service_changes::kinds::{HOLDINGS, IMPORT_ROWS, IMPORTS, LEDGER};
use riffle_service_changes::{Placed, ROW_MALFORMED, Refusal, Synced, columns};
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

/// The kinds of row the area syncs.
const ENTITIES: &[&str] = &[
    HOLDINGS,
    "locations",
    "binders",
    "binder_holdings",
    "ledger_accounts",
    LEDGER,
    IMPORTS,
    IMPORT_ROWS,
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

    /// Keep a readable transaction's lines, and refuse it with the code of the first problem
    /// the core's ledger check finds: a line that is not well formed, money stated on some
    /// lines and not others, or money that does not sum to zero in each currency.
    async fn write_lines(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        let Ok(transaction) = LedgerTransaction::deserialize(fields) else {
            return Ok(Err(ROW_MALFORMED));
        };
        if let Some(problem) = ledger::check(&transaction).first() {
            return Ok(Err(refusal(&problem.code)));
        }
        let written = sqlx::query!(
            r#"INSERT INTO ledger_entries (space_id, transaction_id, line, holding_id, qty, account_id, amount, currency,
                basis_home, home_currency, rate, rate_source, rate_date, acquired_on, acquired_in)
            SELECT $1, $2, line::smallint, holding_id, qty, account_id, amount, currency, basis_home, home_currency,
                rate, rate_source, rate_date, acquired_on, acquired_in
            FROM ROWS FROM (jsonb_to_recordset($3) AS (holding_id text, qty integer, account_id text, amount numeric,
                currency text, basis_home numeric, home_currency text, rate numeric, rate_source text, rate_date date,
                acquired_on date, acquired_in text))
                WITH ORDINALITY AS l(holding_id, qty, account_id, amount, currency, basis_home, home_currency, rate,
                rate_source, rate_date, acquired_on, acquired_in, line)"#,
            placed.space.0,
            placed.row_id,
            fields["entries"]
        )
        .execute(tx)
        .await;
        match written {
            Ok(_) => Ok(Ok(())),
            Err(sqlx::Error::Database(error))
                if riffle_service_changes::malformed(error.code().as_deref()) =>
            {
                Ok(Err(ROW_MALFORMED))
            }
            Err(error) => Err(error.into()),
        }
    }
}

/// A problem's code as a refusal. Every code a problem carries is one of the core's, so none
/// falls through to `sync.row_malformed`.
fn refusal(code: &str) -> &'static str {
    let mut codes = Code::ALL.iter().map(|known| known.as_str());
    codes.find(|known| *known == code).unwrap_or(ROW_MALFORMED)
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
    /// The lot's id in its owner's space.
    pub holding_id: String,
    /// The printing the lot is of, by the catalog's product id.
    pub product_id: Option<String>,
    /// `paper`, `mtgo`, or `arena`.
    pub market: String,
    /// The copies' finish, such as `foil`.
    pub finish: Option<String>,
    /// The copies' condition, on the lot's own scale.
    pub condition: Option<String>,
    /// Where the copies are kept.
    pub location_id: Option<String>,
    /// How many copies the lot holds, as its transactions add up.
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
                    ORDER BY number), '[]') FROM ledger_transactions r),
                'imports', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]') FROM imports r),
                'import_rows', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM import_rows r)
            ) AS "exported!""#
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// Every row the user's devices saved goes, with what the area still had to tell them.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        db::delete_owned(erasure, &["outbox"], user).await?;
        let tables = [
            "import_rows",
            "imports",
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
