//! A product's prices, and the history of one or several products' prices, as the release
//! being served has them.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use riffle_core_api::saturate;
use riffle_service_catalog::released;
use riffle_service_kernel::page::MAX_PAGE_SIZE;
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Problem, Result};
use riffle_service_releases as releases;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{MARKET, Market};

/// What is said beside the price of a vendor whose link may earn Riffle money.
pub const DISCLOSURE: &str =
    "Riffle may be paid a commission when you buy through this vendor's link.";

/// A product's newest prices, one for each vendor and each way it sells the product.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Prices {
    /// The release read from.
    pub release: String,
    /// The prices, by vendor and how each sells the product.
    pub prices: Vec<Price>,
}

/// One vendor's newest price for a product, sold one way, with whose price it is.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Price {
    /// The vendor's id.
    pub vendor: String,
    /// The vendor's name.
    pub vendor_name: String,
    /// Where the vendor sells, such as `paper`.
    pub market: String,
    /// The day, as `YYYY-MM-DD`.
    pub date: String,
    /// The finish priced, such as `nonfoil`.
    pub finish: String,
    /// The language priced, as a code such as `en`.
    pub lang: String,
    /// The condition priced, on the vendor's own scale.
    pub condition: String,
    /// What the price is, such as a sale listing or a buy offer, as the release names it.
    pub kind: String,
    /// The currency, as its code.
    pub currency: String,
    /// A decimal string, as the release gives it.
    pub price: String,
    /// Whose price it is, said beside it as the vendor asks.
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
    /// The release read from.
    pub release: String,
    /// The prices, oldest day first.
    pub points: Vec<Point>,
}

/// Several products' prices by day.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Histories {
    /// The release read from.
    pub release: String,
    /// Each product's prices, in the order the products were named, each product once.
    pub histories: Vec<ProductHistory>,
}

/// One product's prices by day, among others'.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProductHistory {
    /// The product.
    pub product_id: String,
    /// Its prices, oldest day first; none where the release has none that were asked for.
    pub points: Vec<Point>,
}

/// One day's price at one vendor.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Point {
    /// The day, as `YYYY-MM-DD`.
    pub date: String,
    /// The vendor's id.
    pub vendor: String,
    /// The finish priced.
    pub finish: String,
    /// The condition priced, on the vendor's own scale.
    pub condition: String,
    /// What the price is, such as a sale listing or a buy offer, as the release names it.
    pub kind: String,
    /// The currency, as its code.
    pub currency: String,
    /// A decimal string, as the release gives it.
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
    /// Only prices of this kind, such as sale listings or buy offers.
    pub kind: Option<String>,
    /// Only prices from this day on, as `YYYY-MM-DD`, for a client that holds the days before.
    #[param(value_type = Option<String>, format = Date)]
    pub since: Option<String>,
}

impl HistoryAsked {
    /// The first day asked for, if one is, read as a calendar date.
    fn since(&self) -> Result<Option<time::Date>> {
        let day = time::macros::format_description!("[year]-[month]-[day]");
        self.since
            .as_deref()
            .map(|since| time::Date::parse(since, day))
            .transpose()
            .map_err(|_| Problem::field_malformed("since"))
    }
}

/// Whose prices a request for several histories reads.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Products {
    /// Product ids, separated by commas: as many as a page holds, a hundred at most.
    pub products: String,
}

/// The products a request names, each once, in the order named, if it names them in the form
/// the route takes: separated by commas, none empty, and as many as a page holds at most.
fn named(products: &str) -> Result<Vec<String>> {
    let mut named: Vec<String> = Vec::new();
    for product in products.split(',').map(str::trim) {
        if !named.iter().any(|seen| seen == product) {
            named.push(product.to_owned());
        }
    }
    if named.iter().any(String::is_empty) || saturate::<usize, i64>(named.len()) > MAX_PAGE_SIZE {
        return Err(Problem::invalid(
            "market.products_malformed",
            "Products are named separated by commas, a hundred at most.",
        ));
    }
    Ok(named)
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
    let points = histories(&area, &release, &game, vec![product_id], &asked)
        .await?
        .pop()
        .map(|history| history.points)
        .unwrap_or_default();
    let answer = History {
        release: release.clone(),
        points,
    };
    Ok(released(&release, &request, answer))
}

/// Several products' prices by day, each oldest first, from one release and with the same
/// filters as one product's history. A request names a hundred products at most.
#[utoipa::path(
    get,
    path = "/games/{game}/histories",
    tag = "market",
    params(
        ("game" = String, Path, description = "The game."),
        Products,
        HistoryAsked,
    ),
    responses((status = 200, body = Histories))
)]
pub(crate) async fn read_histories(
    State(area): State<Market>,
    request: HeaderMap,
    InPath(game): InPath<String>,
    InQuery(products): InQuery<Products>,
    InQuery(asked): InQuery<HistoryAsked>,
) -> Result<Response> {
    let products = named(&products.products)?;
    let release = area.served().await?;
    let answer = Histories {
        release: release.clone(),
        histories: histories(&area, &release, &game, products, &asked).await?,
    };
    Ok(released(&release, &request, answer))
}

/// The prices by day of products of a game in a release, each product's oldest first, in the
/// order the products are given.
async fn histories(
    area: &Market,
    release: &str,
    game: &str,
    products: Vec<String>,
    asked: &HistoryAsked,
) -> Result<Vec<ProductHistory>> {
    let rows = sqlx::query!(
        r#"SELECT product_id, date::text AS "date!", vendor, finish, condition, kind, currency,
                  price::text AS "price!" FROM prices
           WHERE release = $1 AND game_id = $2 AND product_id = ANY($3)
             AND ($4::text IS NULL OR vendor = $4) AND ($5::text IS NULL OR finish = $5)
             AND ($6::text IS NULL OR currency = $6) AND ($7::text IS NULL OR kind = $7)
             AND ($8::date IS NULL OR date >= $8)
           ORDER BY product_id, date, vendor, finish, condition, kind, currency"#,
        release,
        game,
        &products,
        asked.vendor,
        asked.finish,
        asked.currency,
        asked.kind,
        asked.since()?
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    let mut by_product: HashMap<String, Vec<Point>> = HashMap::new();
    for row in rows {
        by_product.entry(row.product_id).or_default().push(Point {
            date: row.date,
            vendor: row.vendor,
            finish: row.finish,
            condition: row.condition,
            kind: row.kind,
            currency: row.currency,
            price: row.price,
        });
    }
    Ok(products
        .into_iter()
        .map(|product_id| ProductHistory {
            points: by_product.remove(&product_id).unwrap_or_default(),
            product_id,
        })
        .collect())
}

/// What a product sells for at a vendor in one finish: the lowest of its newest prices over
/// the conditions and languages the vendor sells it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SellPrice {
    /// The product priced.
    pub product_id: String,
    /// The finish priced.
    pub finish: String,
    /// A decimal string, as the release gives it.
    pub price: String,
}

impl Market {
    /// What each of a game's products sells for at a vendor, in a currency, by finish, as
    /// the release being served has it. A product the vendor has no such price for is left
    /// out, and so is every product while no release is loaded.
    pub async fn sell_prices(
        &self,
        game: &str,
        vendor: &str,
        currency: &str,
        products: &[String],
    ) -> Result<Vec<SellPrice>> {
        let Some(release) = releases::current(self.inner.db.pool(), &MARKET).await? else {
            return Ok(Vec::new());
        };
        let prices = sqlx::query_as!(
            SellPrice,
            r#"SELECT product_id, finish, min(price)::text AS "price!"
               FROM (SELECT DISTINCT ON (product_id, finish, lang, condition) product_id, finish, price
                     FROM prices
                     WHERE release = $1 AND game_id = $2 AND vendor = $3 AND currency = $4 AND kind = 'sell'
                       AND product_id = ANY($5)
                     ORDER BY product_id, finish, lang, condition, date DESC) newest
               GROUP BY product_id, finish
               ORDER BY product_id, finish"#,
            release,
            game,
            vendor,
            currency,
            products
        )
        .fetch_all(self.inner.db.pool())
        .await?;
        Ok(prices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products_are_read_from_commas_once_each_and_held_to_a_page() {
        assert_eq!(
            named(" m10-bolt,lea-lotus , m10-bolt").unwrap(),
            ["m10-bolt", "lea-lotus"]
        );
        let page: Vec<String> = (0..MAX_PAGE_SIZE).map(|n| format!("p{n}")).collect();
        assert_eq!(named(&page.join(",")).unwrap().len(), page.len());
        for refused in [
            String::new(),
            "a,,b".to_owned(),
            format!("{},extra", page.join(",")),
        ] {
            assert!(named(&refused).is_err(), "{refused:?} is refused");
        }
    }
}
