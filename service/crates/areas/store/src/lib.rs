//! The store area: a store's public page, the accounts that run it, the stock it publishes,
//! and its buylist.
//!
//! A store is a business space, opened by the account whose space it is; its owner names
//! other accounts as its staff, who run it beside them. Its inventory is that space's
//! collection, which stays sealed: the store's devices publish here what is for sale, at what
//! price, and nothing of the books behind it. Its buylist names what it buys at a share of a
//! vendor's sell price from the market data, so its offers follow the market without being
//! written again. A store's page passes moderation before anyone else sees it, and its stock
//! and buylist are shown with it. Anyone can ask which stores have a card in stock and
//! measure the distance to each on their own device. The service takes no payment and keeps
//! no sale: a store's checkout and point of sale are decisions of their own.

#![forbid(unsafe_code)]

mod buylist;
mod staff;
mod stock;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_accounts::Accounts;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, Tx, UserData, UserId, db,
};
use riffle_service_limits::Limiter;
use riffle_service_market::Market;
use riffle_service_moderation::Moderation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use buylist::{BuylistEntry, BuylistOffer};
pub use staff::{MemberCopy, SealedKey, StaffKey, StaffMember, StoreKeys};
pub use stock::{StockLine, StoreStock};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "store";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The kind of shown text the area holds: a store's page.
pub const PAGE: &str = "store.page";

/// The most lines of stock or of a buylist one request sends.
const MOST_LINES: usize = 1000;

/// The store area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    accounts: Accounts,
    market: Market,
    moderation: Moderation,
}

/// What a store says of itself, as its owner and staff write it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StorePage {
    /// Up to 100 characters.
    pub name: String,
    /// Up to 4,000 characters.
    #[serde(default)]
    pub about: String,
    /// Up to 100 characters.
    pub city: String,
    pub region: Option<String>,
    /// An ISO 3166-1 alpha-2 code, such as `US`.
    pub country: String,
    /// Where the store is, for a device to measure its distance from. Both or neither.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// An ISO 4217 code, such as `USD`: what the stock is priced in and the buylist pays in.
    pub currency: String,
    /// The vendor in the market data whose sell prices the buylist's percentages are of.
    /// With none, the buylist makes no offers.
    pub buylist_vendor: Option<String>,
}

/// A store, as a reader may see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StoreView {
    /// The store's business space.
    pub store_id: Uuid,
    pub name: String,
    pub about: String,
    pub city: String,
    pub region: Option<String>,
    pub country: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub currency: String,
    pub buylist_vendor: Option<String>,
    /// `shown`; or, which only its owner and staff see, `held` while the page waits for
    /// moderation, or `hidden` by a decision.
    pub moderation: String,
    #[serde(with = "time::serde::rfc3339")]
    pub opened_at: OffsetDateTime,
    /// When its stock was last published.
    #[serde(with = "time::serde::rfc3339::option")]
    pub stock_published_at: Option<OffsetDateTime>,
}

/// Who runs a store, as the signed-in user does.
#[derive(Debug, PartialEq)]
enum Role {
    Owner,
    Staff,
}

impl Store {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        accounts: Accounts,
        market: Market,
        moderation: Moderation,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                accounts,
                market,
                moderation,
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/store`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(open))
            .routes(routes!(managed))
            .routes(routes!(read_page, update, close))
            .routes(routes!(staff::list_staff))
            .routes(routes!(staff::add_staff, staff::remove_staff))
            .routes(routes!(staff::read_keys, staff::seal_key))
            .routes(routes!(stock::read_stock, stock::publish_stock))
            .routes(routes!(stock::search))
            .routes(routes!(buylist::read_buylist, buylist::set_buylist))
            .with_state(self.clone())
    }

    /// A transaction for a reader: one who is signed in also sees the stores they run, and
    /// anyone sees the stores moderation shows.
    async fn reading(&self, actor: Option<&Actor>) -> Result<Tx> {
        Ok(match actor {
            Some(actor) => self.inner.db.acting_as(actor).await?,
            None => self.inner.db.begin().await?,
        })
    }

    /// Check a page's words, and show the page or hold it as moderation says. A page hidden
    /// by a decision stays hidden however it is written.
    async fn moderate_page(
        &self,
        tx: &mut PgConnection,
        user: UserId,
        store: Uuid,
        page: &StorePage,
    ) -> Result<()> {
        let text = page_text(&page.name, &page.city, page.region.as_deref(), &page.about);
        let visibility = self
            .inner
            .moderation
            .gate(&mut *tx, user, PAGE, store, &text)
            .await?;
        sqlx::query!(
            "UPDATE stores SET moderation = CASE WHEN moderation = 'hidden' THEN 'hidden' ELSE $2 END \
             WHERE store_id = $1",
            store,
            visibility.as_str()
        )
        .execute(tx)
        .await?;
        Ok(())
    }
}

/// What the signed-in user is to a store they run, or not found.
async fn role(tx: &mut PgConnection, user: UserId, store: Uuid) -> Result<Role> {
    let found = sqlx::query!(
        r#"SELECT owner_id = $2 AS "owner!", staffed(store_id) AS "staff!" FROM stores WHERE store_id = $1"#,
        store,
        user.0
    )
    .fetch_optional(tx)
    .await?;
    match found {
        Some(found) if found.owner => Ok(Role::Owner),
        Some(found) if found.staff => Ok(Role::Staff),
        _ => Err(Problem::not_found()),
    }
}

/// Go on only for the store's owner: its staff are refused, and anyone else finds nothing.
async fn owning(tx: &mut PgConnection, user: UserId, store: Uuid) -> Result<()> {
    match role(tx, user, store).await? {
        Role::Owner => Ok(()),
        Role::Staff => Err(Problem::forbidden()),
    }
}

/// Refuse more lines of stock or of a buylist than one request sends.
fn at_most_lines(sent: usize) -> Result<()> {
    if sent > MOST_LINES {
        return Err(Problem::invalid(
            "store.too_many_lines",
            "One request sends at most a thousand lines.",
        )
        .with("most", MOST_LINES as u64));
    }
    Ok(())
}

/// Whether a database error says what was sent was not in the shape the area's tables take.
fn malformed(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(database)
        if riffle_service_changes::malformed(database.code().as_deref()))
}

/// The stores the transaction may see: one, or those the acting user runs as owner or staff.
async fn stores(
    tx: &mut PgConnection,
    store: Option<Uuid>,
    run_by_reader: bool,
) -> Result<Vec<StoreView>> {
    Ok(sqlx::query_as!(
        StoreView,
        "SELECT store_id, name, about, city, region, country, latitude, longitude, currency, buylist_vendor, \
         moderation, opened_at, stock_published_at FROM stores \
         WHERE ($1::uuid IS NULL OR store_id = $1) AND (NOT $2 OR owner_id = kernel.acting_user() OR staffed(store_id)) \
         ORDER BY opened_at",
        store,
        run_by_reader
    )
    .fetch_all(tx)
    .await?)
}

/// One store the transaction may see.
async fn view(tx: &mut PgConnection, store: Uuid) -> Result<StoreView> {
    stores(tx, Some(store), false)
        .await?
        .pop()
        .ok_or_else(Problem::not_found)
}

/// The words of a page that moderation reads.
fn page_text(name: &str, city: &str, region: Option<&str>, about: &str) -> String {
    [name, city, region.unwrap_or_default(), about]
        .join("\n")
        .trim()
        .to_owned()
}

/// The refusal of a page that is not in the shape a store's page takes.
fn page_malformed() -> Problem {
    Problem::invalid(
        "store.page_malformed",
        "A store has a name and a city of up to 100 characters, a country code, a currency code, \
         and both coordinates or neither.",
    )
}

/// Write a store's page, held until moderation has looked at it.
async fn write_page(
    tx: &mut PgConnection,
    user: UserId,
    store: Uuid,
    page: &StorePage,
    opening: bool,
) -> Result<()> {
    if page.name.trim().is_empty() || page.city.trim().is_empty() {
        return Err(page_malformed());
    }
    let written = if opening {
        sqlx::query!(
            "INSERT INTO stores (store_id, owner_id, name, about, city, region, country, latitude, longitude, \
             currency, buylist_vendor, moderation) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'held')",
            store,
            user.0,
            page.name.trim(),
            page.about.trim(),
            page.city.trim(),
            page.region.as_deref().map(str::trim),
            page.country,
            page.latitude,
            page.longitude,
            page.currency,
            page.buylist_vendor
        )
        .execute(tx)
        .await
    } else {
        sqlx::query!(
            "UPDATE stores SET name = $2, about = $3, city = $4, region = $5, country = $6, latitude = $7, \
             longitude = $8, currency = $9, buylist_vendor = $10 WHERE store_id = $1",
            store,
            page.name.trim(),
            page.about.trim(),
            page.city.trim(),
            page.region.as_deref().map(str::trim),
            page.country,
            page.latitude,
            page.longitude,
            page.currency,
            page.buylist_vendor
        )
        .execute(tx)
        .await
    };
    match written {
        Ok(_) => Ok(()),
        Err(error) if malformed(&error) => Err(page_malformed()),
        Err(error) if riffle_service_kernel::problem::is_unique_violation(&error) => Err(
            Problem::conflict("store.already_open", "This account already has a store."),
        ),
        Err(error) => Err(error.into()),
    }
}

/// Open a store as the signed-in account's business space. Its page is shown once it has
/// passed moderation.
#[utoipa::path(post, path = "/stores", tag = "store", params(Key), request_body = StorePage,
    responses((status = 201, body = StoreView)))]
async fn open(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    Body(page): Body<StorePage>,
) -> Result<Response> {
    let store = actor.space.0;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let user = actor.user;
    let opened = once(
        &mut tx,
        &actor,
        &key,
        page,
        StatusCode::CREATED,
        move |tx, page| {
            Box::pin(async move {
                write_page(tx, user, store, &page, true).await?;
                area.moderate_page(tx, user, store, &page).await?;
                view(tx, store).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(opened)
}

/// The stores the signed-in user runs, as owner or staff.
#[utoipa::path(get, path = "/managed", tag = "store", responses((status = 200, body = [StoreView])))]
async fn managed(State(area): State<Store>, actor: Actor) -> Result<Json<Vec<StoreView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let stores = stores(&mut tx, None, true).await?;
    Ok(Json(stores))
}

/// A store's page. Anyone reads it, signed in or out, once moderation shows it; before then
/// only its owner and staff do.
#[utoipa::path(get, path = "/stores/{store_id}", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store.")), responses((status = 200, body = StoreView)))]
async fn read_page(
    State(area): State<Store>,
    actor: Option<Actor>,
    InPath(store): InPath<Uuid>,
) -> Result<Json<StoreView>> {
    let mut tx = area.reading(actor.as_ref()).await?;
    Ok(Json(view(&mut tx, store).await?))
}

/// Replace a store's page. Its owner and staff do. The new text passes moderation before
/// others see it again.
#[utoipa::path(put, path = "/stores/{store_id}", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), Key), request_body = StorePage,
    responses((status = 200, body = StoreView)))]
async fn update(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath(store): InPath<Uuid>,
    Body(page): Body<StorePage>,
) -> Result<Response> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let user = actor.user;
    let updated = once(
        &mut tx,
        &actor,
        &key,
        page,
        StatusCode::OK,
        move |tx, page| {
            Box::pin(async move {
                role(tx, user, store).await?;
                write_page(tx, user, store, &page, false).await?;
                area.moderate_page(tx, user, store, &page).await?;
                view(tx, store).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(updated)
}

/// Close a store: its page, staff, stock, and buylist go. Only its owner closes it.
#[utoipa::path(delete, path = "/stores/{store_id}", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), Key), responses((status = 204)))]
async fn close(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath(store): InPath<Uuid>,
) -> Result<Response> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let user = actor.user;
    let closed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                owning(tx, user, store).await?;
                sqlx::query!("DELETE FROM stores WHERE store_id = $1", store)
                    .execute(&mut **tx)
                    .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(closed)
}

#[async_trait]
impl UserData for Store {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The store the user opened, with its staff, stock, and buylist, and the stores whose
    /// staff they are on.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'stores', (SELECT coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object(
                    'staff', (SELECT coalesce(jsonb_agg(to_jsonb(m) - 'store_id' ORDER BY m.added_at), '[]')
                        FROM staff m WHERE m.store_id = s.store_id),
                    'stock', (SELECT coalesce(jsonb_agg(to_jsonb(k) - 'store_id'
                        ORDER BY k.game_id, k.product_id, k.finish, k.lang, k.condition), '[]')
                        FROM stock k WHERE k.store_id = s.store_id),
                    'buylist', (SELECT coalesce(jsonb_agg(to_jsonb(b) - 'store_id'
                        ORDER BY b.game_id, b.product_id, b.finish), '[]')
                        FROM buylist b WHERE b.store_id = s.store_id))), '[]')
                    FROM stores s WHERE s.owner_id = $1),
                'staff_of', (SELECT coalesce(jsonb_agg(to_jsonb(m) - 'user_id' ORDER BY m.added_at), '[]')
                    FROM staff m WHERE m.user_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// The store the user opened goes, with its staff, stock, and buylist, and so do their
    /// place on any other store's staff, their copies of its keys, and the keys of their
    /// writes.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        sqlx::query!("DELETE FROM stores WHERE owner_id = $1", user.0)
            .execute(&mut *erasure)
            .await?;
        db::delete_owned(
            erasure,
            &["staff_keys", "staff", "idempotency_keys", "outbox"],
            user,
        )
        .await?;
        Ok(())
    }
}

#[async_trait]
impl Moderated for Store {
    fn kinds(&self) -> &'static [&'static str] {
        &[PAGE]
    }

    async fn shown(&self, _kind: &str, id: Uuid) -> Result<Option<Shown>> {
        let mut tx = self.inner.db.moderating().await?;
        let found = sqlx::query!(
            "SELECT owner_id, name, city, region, about FROM stores WHERE store_id = $1",
            id
        )
        .fetch_optional(&mut *tx)
        .await?;
        Ok(found.map(|row| Shown {
            author: UserId(row.owner_id),
            text: page_text(&row.name, &row.city, row.region.as_deref(), &row.about),
        }))
    }

    async fn hide(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(
            id,
            "UPDATE stores SET moderation = 'hidden' WHERE store_id = $1",
        )
        .await
    }

    async fn restore(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(
            id,
            "UPDATE stores SET moderation = 'shown' WHERE store_id = $1",
        )
        .await
    }

    /// A removed page's words are cleared and the store stays hidden, with its stock and
    /// buylist, until its owner or staff write a page that passes moderation.
    async fn remove(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(
            id,
            "UPDATE stores SET name = '', about = '', city = '', region = NULL, moderation = 'held' \
             WHERE store_id = $1",
        )
        .await
    }
}

impl Store {
    async fn moderate(&self, id: Uuid, statement: &'static str) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
        Ok(tx.commit().await?)
    }
}
