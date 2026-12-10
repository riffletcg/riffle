//! Riffle's own count of the price links people follow. A client says a link was followed
//! and then opens the vendor's page itself; the count has no user and no address in it.

use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::request::Body;
use riffle_service_kernel::{Problem, Result};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::Market;

/// A price link that was followed.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Followed {
    /// The game of the product.
    pub game_id: String,
    /// The vendor whose link was followed.
    pub vendor: String,
    /// The product the link was for.
    pub product_id: String,
}

/// Count a followed link to a price the release being served has.
#[utoipa::path(post, path = "/clicks", tag = "market", request_body = Followed,
    responses((status = 204)))]
pub(crate) async fn count(
    State(area): State<Market>,
    Body(followed): Body<Followed>,
) -> Result<StatusCode> {
    let release = area.served().await?;
    let mut tx = area.inner.db.begin().await?;
    let counted = sqlx::query!(
        "INSERT INTO price_link_clicks (date, vendor, product_id, clicks) \
         SELECT (now() AT TIME ZONE 'UTC')::date, $2, $3, 1 \
         WHERE EXISTS (SELECT FROM prices WHERE release = $1 AND game_id = $4 AND vendor = $2 AND product_id = $3) \
         ON CONFLICT (date, vendor, product_id) DO UPDATE SET clicks = price_link_clicks.clicks + 1",
        release,
        followed.vendor,
        followed.product_id,
        followed.game_id
    )
    .execute(&mut *tx)
    .await?;
    if counted.rows_affected() == 0 {
        return Err(Problem::not_found());
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
