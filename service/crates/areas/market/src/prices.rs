//! A product's prices, as the release being served has them.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use riffle_service_catalog::released;
use riffle_service_kernel::Result;
use riffle_service_kernel::request::{InPath, InQuery};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::Market;

/// What is said beside the price of a vendor whose link may earn Riffle money.
pub const DISCLOSURE: &str =
    "Riffle may be paid a commission when you buy through this vendor's link.";

/// A product's newest prices, one for each vendor and each way it sells the product.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Prices {
    pub release: String,
    pub prices: Vec<Price>,
}

/// One vendor's newest price for a product, sold one way, with whose price it is.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Price {
    pub vendor: String,
    pub vendor_name: String,
    pub market: String,
    /// The day, as `YYYY-MM-DD`.
    pub date: String,
    pub finish: String,
    pub lang: String,
    pub condition: String,
    /// What the price is, such as a sale listing or a buy offer, as the release names it.
    pub kind: String,
    pub currency: String,
    /// A decimal string, as the release gives it.
    pub price: String,
    pub attribution: String,
    /// Whether Riffle may be paid for a purchase through this vendor's link.
    pub affiliate: bool,
    /// Said beside the price when it is an affiliate's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disclosure: Option<String>,
}

/// A product's prices by day.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct History {
    pub release: String,
    pub points: Vec<Point>,
}

/// One day's price at one vendor.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Point {
    /// The day, as `YYYY-MM-DD`.
    pub date: String,
    pub vendor: String,
    pub finish: String,
    pub currency: String,
    pub price: String,
}

/// Which prices a history holds.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HistoryAsked {
    /// Only this vendor's.
    pub vendor: Option<String>,
    /// Only this finish.
    pub finish: Option<String>,
    /// Only prices in this currency.
    pub currency: Option<String>,
}

struct PriceRow {
    vendor: String,
    vendor_name: String,
    market: String,
    date: String,
    finish: String,
    lang: String,
    condition: String,
    kind: String,
    currency: String,
    price: String,
    attribution: String,
    affiliate: bool,
}

/// A product's newest prices.
#[utoipa::path(
    get,
    path = "/games/{game}/products/{product_id}/prices",
    tag = "market",
    params(
        ("game" = String, Path, description = "The game."),
        ("product_id" = String, Path, description = "The product."),
    ),
    responses((status = 200, body = Prices))
)]
pub(crate) async fn read_prices(
    State(area): State<Market>,
    request: HeaderMap,
    InPath((game, product_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = area.served().await?;
    let rows = sqlx::query_as!(
        PriceRow,
        r#"SELECT DISTINCT ON (p.vendor, p.finish, p.lang, p.condition, p.kind, p.currency)
                  p.vendor, v.name AS vendor_name, v.market, p.date::text AS "date!", p.finish, p.lang, p.condition, p.kind,
                  p.currency, p.price::text AS "price!", v.attribution, v.affiliate
           FROM prices p JOIN vendors v ON v.release = p.release AND v.vendor = p.vendor
           WHERE p.release = $1 AND p.game_id = $2 AND p.product_id = $3
           ORDER BY p.vendor, p.finish, p.lang, p.condition, p.kind, p.currency, p.date DESC"#,
        release,
        game,
        product_id
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    let prices = rows
        .into_iter()
        .map(|row| Price {
            disclosure: row.affiliate.then(|| DISCLOSURE.to_owned()),
            vendor: row.vendor,
            vendor_name: row.vendor_name,
            market: row.market,
            date: row.date,
            finish: row.finish,
            lang: row.lang,
            condition: row.condition,
            kind: row.kind,
            currency: row.currency,
            price: row.price,
            attribution: row.attribution,
            affiliate: row.affiliate,
        })
        .collect();
    let answer = Prices {
        release: release.clone(),
        prices,
    };
    Ok(released(&release, &request, answer))
}

/// A product's prices by day, oldest first.
#[utoipa::path(
    get,
    path = "/games/{game}/products/{product_id}/history",
    tag = "market",
    params(
        ("game" = String, Path, description = "The game."),
        ("product_id" = String, Path, description = "The product."),
        HistoryAsked,
    ),
    responses((status = 200, body = History))
)]
pub(crate) async fn read_history(
    State(area): State<Market>,
    request: HeaderMap,
    InPath((game, product_id)): InPath<(String, String)>,
    InQuery(asked): InQuery<HistoryAsked>,
) -> Result<Response> {
    let release = area.served().await?;
    let points = sqlx::query_as!(
        Point,
        r#"SELECT date::text AS "date!", vendor, finish, currency, price::text AS "price!" FROM prices
           WHERE release = $1 AND game_id = $2 AND product_id = $3
             AND ($4::text IS NULL OR vendor = $4) AND ($5::text IS NULL OR finish = $5)
             AND ($6::text IS NULL OR currency = $6)
           ORDER BY date, vendor, finish, currency"#,
        release,
        game,
        product_id,
        asked.vendor,
        asked.finish,
        asked.currency
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    let answer = History {
        release: release.clone(),
        points,
    };
    Ok(released(&release, &request, answer))
}
