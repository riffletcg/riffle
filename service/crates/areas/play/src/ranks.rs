//! A player's rank and rating on each ladder they play, in each game's own measure, from the
//! readings their devices saved and let the service read.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::{Actor, Result};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::Play;

/// The newest reading on one ladder.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Reading {
    /// The client or market the ladder is in, such as `arena`.
    pub market: String,
    /// The ladder within the market, such as `constructed`.
    pub ladder: String,
    /// The rank, in the game's own words, such as `Mythic 312`.
    pub rank: Option<String>,
    /// The rating, as a decimal written out, so no digit is lost.
    pub rating: Option<String>,
    /// When the reading was taken.
    #[serde(with = "time::serde::rfc3339")]
    pub as_of: OffsetDateTime,
    /// `companion`, `import`, or `hand`.
    pub source: String,
}

/// The reader's newest readable rank reading on each ladder.
#[utoipa::path(get, path = "/ranks", tag = "play", responses((status = 200, body = [Reading])))]
pub(crate) async fn latest(State(area): State<Play>, actor: Actor) -> Result<Json<Vec<Reading>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let readings = sqlx::query_as!(
        Reading,
        r#"SELECT DISTINCT ON (market, ladder) market AS "market!", ladder AS "ladder!", rank, rating::text,
                  as_of AS "as_of!", source AS "source!"
           FROM rank_readings WHERE space_id = $1 AND key_id IS NULL
           ORDER BY market, ladder, as_of DESC"#,
        actor.space.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(readings))
}
