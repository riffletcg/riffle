//! What a store has for sale, as its devices publish it from its collection, and which
//! stores have a card in stock.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, Tx, UserId};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as Stored;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{Store, at_most_lines, malformed, role, view};

/// The most products one search for stock names.
const MOST_SOUGHT: usize = 100;

/// Copies of a product a store has for sale in one finish, language, and condition, and the
/// price of one in the store's currency.
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct StockLine {
    pub game_id: String,
    pub product_id: String,
    pub finish: String,
    pub lang: String,
    pub condition: String,
    /// How many copies are for sale. Publishing a line with none takes it off sale.
    pub quantity: i32,
    /// A decimal written out, so no digit is lost.
    pub price: String,
}

/// Lines of stock to publish. Each replaces the line of the same product, finish, language,
/// and condition, and the rest stay as they were.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PublishedStock {
    pub lines: Vec<StockLine>,
}

/// A store that has some of the products sought, where it is, and the lines it has of them.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StoreStock {
    pub store_id: Uuid,
    pub name: String,
    pub city: String,
    pub region: Option<String>,
    pub country: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub currency: String,
    pub lines: Vec<StockLine>,
}

/// The products to find in stock.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Sought {
    /// The game the products are of.
    pub game_id: String,
    /// Up to 100 product ids, separated by commas.
    pub products: String,
}

/// Where a page of a store's stock starts after.
type Position = (String, String, String, String, String);

/// Publish lines of a store's stock. Its owner and staff do, from what the store's collection
/// holds.
#[utoipa::path(post, path = "/stores/{store_id}/stock", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), Key), request_body = PublishedStock,
    responses((status = 204)))]
pub(crate) async fn publish_stock(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath(store): InPath<Uuid>,
    Body(published): Body<PublishedStock>,
) -> Result<Response> {
    at_most_lines(published.lines.len())?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let user = actor.user;
    let done = once(
        &mut tx,
        &actor,
        &key,
        published,
        StatusCode::NO_CONTENT,
        move |tx, published| Box::pin(write_stock(tx, user, store, published)),
    )
    .await?;
    tx.commit().await?;
    Ok(done)
}

/// Write lines of a store's stock for someone who runs it.
async fn write_stock(
    tx: &mut Tx,
    user: UserId,
    store: Uuid,
    published: PublishedStock,
) -> Result<()> {
    role(tx, user, store).await?;
    let written = sqlx::query!(
        r#"WITH sent AS (
               SELECT DISTINCT ON (game_id, product_id, finish, lang, condition) *
               FROM ROWS FROM (jsonb_to_recordset($2) AS (game_id text, product_id text, finish text, lang text,
                   condition text, quantity integer, price numeric))
                   WITH ORDINALITY AS l(game_id, product_id, finish, lang, condition, quantity, price, n)
               ORDER BY game_id, product_id, finish, lang, condition, n DESC
           ), taken AS (
               DELETE FROM stock k USING sent
               WHERE k.store_id = $1 AND sent.quantity = 0
                 AND (k.game_id, k.product_id, k.finish, k.lang, k.condition)
                   = (sent.game_id, sent.product_id, sent.finish, sent.lang, sent.condition)
           )
           INSERT INTO stock (store_id, game_id, product_id, finish, lang, condition, quantity, price)
           SELECT $1, game_id, product_id, finish, lang, condition, quantity, price FROM sent
           WHERE quantity IS DISTINCT FROM 0
           ON CONFLICT (store_id, game_id, product_id, finish, lang, condition)
           DO UPDATE SET quantity = excluded.quantity, price = excluded.price"#,
        store,
        json!(published.lines)
    )
    .execute(&mut **tx)
    .await;
    match written {
        Err(error) if malformed(&error) => {
            return Err(Problem::invalid(
                "store.line_malformed",
                "A line names a product, its finish, language, and condition, how many copies \
                 are for sale, and the price of one.",
            ));
        }
        written => written?,
    };
    sqlx::query!(
        "UPDATE stores SET stock_published_at = now() WHERE store_id = $1",
        store
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A store's stock, a page at a time. Anyone reads it, signed in or out, once moderation shows
/// the store's page; before then only its owner and staff do.
#[utoipa::path(get, path = "/stores/{store_id}/stock", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), PageRequest),
    responses((status = 200, body = Page<StockLine>)))]
pub(crate) async fn read_stock(
    State(area): State<Store>,
    actor: Option<Actor>,
    InPath(store): InPath<Uuid>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<StockLine>>> {
    let after: Option<Position> = page.after()?;
    let mut tx = area.reading(actor.as_ref()).await?;
    view(&mut tx, store).await?;
    let lines = sqlx::query_as!(
        StockLine,
        r#"SELECT game_id, product_id, finish, lang, condition, quantity, price::text AS "price!"
           FROM stock
           WHERE store_id = $1
             AND ($2::text IS NULL OR (game_id, product_id, finish, lang, condition) > ($2, $3, $4, $5, $6))
           ORDER BY game_id, product_id, finish, lang, condition
           LIMIT $7"#,
        store,
        after.as_ref().map(|at| at.0.as_str()),
        after.as_ref().map(|at| at.1.as_str()),
        after.as_ref().map(|at| at.2.as_str()),
        after.as_ref().map(|at| at.3.as_str()),
        after.as_ref().map(|at| at.4.as_str()),
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(lines, page.size(), |line: &StockLine| {
        (
            line.game_id.clone(),
            line.product_id.clone(),
            line.finish.clone(),
            line.lang.clone(),
            line.condition.clone(),
        )
    })))
}

/// The stores that have any of a game's products in stock, and what they have of them, for
/// anyone, signed in or out. The answer says where each store is, so the reader's device can
/// measure how far it is: the reader's own place is never sent.
#[utoipa::path(get, path = "/stock", tag = "store", params(Sought, PageRequest),
    responses((status = 200, body = Page<StoreStock>)))]
pub(crate) async fn search(
    State(area): State<Store>,
    InQuery(sought): InQuery<Sought>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<StoreStock>>> {
    let products: Vec<String> = sought
        .products
        .split(',')
        .map(str::trim)
        .filter(|product| !product.is_empty())
        .map(str::to_owned)
        .collect();
    if products.is_empty() || products.len() > MOST_SOUGHT {
        return Err(Problem::invalid(
            "store.products_malformed",
            "A search names one to a hundred products, separated by commas.",
        ));
    }
    let after: Option<Uuid> = page.after()?;
    // Only stores moderation shows are found, whoever asks.
    let mut tx = area.inner.db.begin().await?;
    let found = sqlx::query!(
        r#"SELECT s.store_id, s.name, s.city, s.region, s.country, s.latitude, s.longitude, s.currency,
                  jsonb_agg(jsonb_build_object('game_id', k.game_id, 'product_id', k.product_id,
                      'finish', k.finish, 'lang', k.lang, 'condition', k.condition, 'quantity', k.quantity,
                      'price', k.price::text)
                      ORDER BY k.product_id, k.finish, k.lang, k.condition) AS "lines!: Stored<Vec<StockLine>>"
           FROM stores s JOIN stock k ON k.store_id = s.store_id
           WHERE s.moderation = 'shown' AND k.game_id = $1 AND k.product_id = ANY($2)
             AND ($3::uuid IS NULL OR s.store_id > $3)
           GROUP BY s.store_id
           ORDER BY s.store_id
           LIMIT $4"#,
        sought.game_id,
        &products,
        after,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    let stores = found
        .into_iter()
        .map(|row| StoreStock {
            store_id: row.store_id,
            name: row.name,
            city: row.city,
            region: row.region,
            country: row.country,
            latitude: row.latitude,
            longitude: row.longitude,
            currency: row.currency,
            lines: row.lines.0,
        })
        .collect();
    Ok(Json(Page::new(
        stores,
        page.size(),
        |store: &StoreStock| store.store_id,
    )))
}
