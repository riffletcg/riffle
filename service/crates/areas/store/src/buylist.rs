//! What a store buys, and what it offers for each card: a share of its buylist vendor's sell
//! price in the market data being served, so its offers follow the market.

use std::collections::BTreeMap;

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
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Store, at_most_lines, malformed, role, view};

/// A product a store buys in one finish, at a share of its buylist vendor's sell price.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct BuylistEntry {
    pub game_id: String,
    pub product_id: String,
    pub finish: String,
    /// The share of the vendor's price the store pays, from 1 to 100 percent. An entry sent
    /// with 0 is taken off the buylist.
    pub percent: i32,
    /// How many copies the store still takes, or none for no limit.
    pub wanted: Option<i32>,
}

/// Entries to set on a buylist. Each replaces the entry of the same product and finish, and
/// the rest stay as they were.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct BuylistEntries {
    pub entries: Vec<BuylistEntry>,
}

/// A product a store buys, and what it offers for one copy today.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct BuylistOffer {
    pub game_id: String,
    pub product_id: String,
    pub finish: String,
    pub percent: i32,
    pub wanted: Option<i32>,
    /// The store's currency.
    pub currency: String,
    /// What the store pays for one copy, to the cent, as a decimal string. None when the
    /// store names no buylist vendor, or the market data has no price of that vendor's for
    /// the product, in that finish and currency.
    pub offer: Option<String>,
}

/// Where a page of a buylist starts after.
type Position = (String, String, String);

/// A share of a price, rounded half up to the cent, as a decimal string; none when the price
/// is not a decimal.
fn offer(price: &str, percent: i32) -> Option<String> {
    let (whole, fraction) = price.split_once('.').unwrap_or((price, ""));
    if fraction.len() > 6 || !fraction.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let millionths =
        whole.parse::<i128>().ok()? * 1_000_000 + format!("{fraction:0<6}").parse::<i128>().ok()?;
    let cents = (millionths * i128::from(percent) + 500_000) / 1_000_000;
    Some(format!("{}.{:02}", cents / 100, cents % 100))
}

/// Set entries on a store's buylist. Its owner and staff do.
#[utoipa::path(post, path = "/stores/{store_id}/buylist", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), Key), request_body = BuylistEntries,
    responses((status = 204)))]
pub(crate) async fn set_buylist(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath(store): InPath<Uuid>,
    Body(sent): Body<BuylistEntries>,
) -> Result<Response> {
    at_most_lines(sent.entries.len())?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let user = actor.user;
    let done = once(
        &mut tx,
        &actor,
        &key,
        sent,
        StatusCode::NO_CONTENT,
        move |tx, sent| Box::pin(write_buylist(tx, user, store, sent)),
    )
    .await?;
    tx.commit().await?;
    Ok(done)
}

/// Write entries of a store's buylist for someone who runs it.
async fn write_buylist(tx: &mut Tx, user: UserId, store: Uuid, sent: BuylistEntries) -> Result<()> {
    role(tx, user, store).await?;
    let written = sqlx::query!(
        r#"WITH sent AS (
               SELECT DISTINCT ON (game_id, product_id, finish) *
               FROM ROWS FROM (jsonb_to_recordset($2) AS (game_id text, product_id text, finish text,
                   percent integer, wanted integer))
                   WITH ORDINALITY AS e(game_id, product_id, finish, percent, wanted, n)
               ORDER BY game_id, product_id, finish, n DESC
           ), taken AS (
               DELETE FROM buylist b USING sent
               WHERE b.store_id = $1 AND sent.percent = 0
                 AND (b.game_id, b.product_id, b.finish) = (sent.game_id, sent.product_id, sent.finish)
           )
           INSERT INTO buylist (store_id, game_id, product_id, finish, percent, wanted)
           SELECT $1, game_id, product_id, finish, percent, wanted FROM sent
           WHERE percent IS DISTINCT FROM 0
           ON CONFLICT (store_id, game_id, product_id, finish)
           DO UPDATE SET percent = excluded.percent, wanted = excluded.wanted"#,
        store,
        json!(sent.entries)
    )
    .execute(&mut **tx)
    .await;
    match written {
        Err(error) if malformed(&error) => {
            return Err(Problem::invalid(
                "store.entry_malformed",
                "An entry names a product and its finish, a share of 1 to 100 percent, and how \
                 many copies are wanted, if it says.",
            ));
        }
        written => written?,
    };
    Ok(())
}

/// A store's buylist, a page at a time, with what it offers for each entry today. Anyone reads
/// it, signed in or out, once moderation shows the store's page; before then only its owner
/// and staff do.
#[utoipa::path(get, path = "/stores/{store_id}/buylist", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), PageRequest),
    responses((status = 200, body = Page<BuylistOffer>)))]
pub(crate) async fn read_buylist(
    State(area): State<Store>,
    actor: Option<Actor>,
    InPath(store): InPath<Uuid>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<BuylistOffer>>> {
    let after: Option<Position> = page.after()?;
    let mut tx = area.reading(actor.as_ref()).await?;
    let buyer = view(&mut tx, store).await?;
    let entries = sqlx::query_as!(
        BuylistEntry,
        "SELECT game_id, product_id, finish, percent, wanted FROM buylist
         WHERE store_id = $1 AND ($2::text IS NULL OR (game_id, product_id, finish) > ($2, $3, $4))
         ORDER BY game_id, product_id, finish
         LIMIT $5",
        store,
        after.as_ref().map(|at| at.0.as_str()),
        after.as_ref().map(|at| at.1.as_str()),
        after.as_ref().map(|at| at.2.as_str()),
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut prices = BTreeMap::new();
    if let Some(vendor) = &buyer.buylist_vendor {
        let mut by_game: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for entry in &entries {
            by_game
                .entry(&entry.game_id)
                .or_default()
                .push(entry.product_id.clone());
        }
        for (game, products) in by_game {
            for price in area
                .inner
                .market
                .sell_prices(game, vendor, &buyer.currency, &products)
                .await?
            {
                prices.insert((game, price.product_id, price.finish), price.price);
            }
        }
    }
    let offers = entries
        .iter()
        .map(|entry| BuylistOffer {
            game_id: entry.game_id.clone(),
            product_id: entry.product_id.clone(),
            finish: entry.finish.clone(),
            percent: entry.percent,
            wanted: entry.wanted,
            currency: buyer.currency.clone(),
            offer: prices
                .get(&(
                    entry.game_id.as_str(),
                    entry.product_id.clone(),
                    entry.finish.clone(),
                ))
                .and_then(|price: &String| offer(price, entry.percent)),
        })
        .collect();
    Ok(Json(Page::new(
        offers,
        page.size(),
        |offer: &BuylistOffer| {
            (
                offer.game_id.clone(),
                offer.product_id.clone(),
                offer.finish.clone(),
            )
        },
    )))
}

#[cfg(test)]
mod tests {
    use super::offer;

    #[test]
    fn an_offer_is_the_share_of_the_price_rounded_half_up_to_the_cent() {
        assert_eq!(offer("1.010000", 50).as_deref(), Some("0.51"));
        assert_eq!(offer("1.000000", 50).as_deref(), Some("0.50"));
        assert_eq!(offer("200.15", 60).as_deref(), Some("120.09"));
        assert_eq!(offer("3", 100).as_deref(), Some("3.00"));
        assert_eq!(offer("0.010000", 1).as_deref(), Some("0.00"));
    }

    #[test]
    fn a_price_that_is_not_a_decimal_makes_no_offer() {
        assert_eq!(offer("1.2345678", 50), None);
        assert_eq!(offer("1.-5", 50), None);
        assert_eq!(offer("one", 50), None);
    }
}
