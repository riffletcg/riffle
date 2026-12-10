//! Telling people when the prices of a release meet their alerts.
//!
//! An alert is a row a person's devices sync, readable here only where its owner let the
//! service read their alerts. After each load, every readable alert is held against the
//! newest day of prices: one met on a day newer than the last it was told of is told
//! through notifications, once. Its owner is asked again just before, since they may have
//! taken back their consent after the alert was read; and the notice is written to the
//! area's outbox in the transaction that records the day told of, so the two stand or fall
//! together.

use riffle_service_kernel::{Result, UserId, db};
use riffle_service_notifications::{Notice, kinds, notice};
use serde_json::json;
use time::Date;
use uuid::Uuid;

use crate::{AREA, Market};

#[derive(sqlx::FromRow)]
struct Alert {
    space_id: Uuid,
    row_id: String,
    game_id: String,
    product_id: String,
    finish: Option<String>,
    currency: String,
    below: String,
    vendor: Option<String>,
    noticed_on: Option<Date>,
}

struct Met {
    date: Date,
    vendor: String,
    price: String,
}

/// Tell everyone whose alert the newest prices meet, and remember the day told of.
pub(crate) async fn tell(market: &Market) -> Result<()> {
    let release = market.served().await?;
    let mut relay = market.inner.relay.begin().await?;
    db::enter(&mut relay, AREA).await?;
    let alerts = sqlx::query_as::<_, Alert>(
        "SELECT a.space_id, a.row_id, a.game_id, a.product_id, a.finish, a.currency, a.below::text AS below, \
                a.vendor, n.noticed_on \
         FROM price_alerts a LEFT JOIN alerts_noticed n ON n.space_id = a.space_id AND n.alert_id = a.row_id \
         WHERE a.key_id IS NULL",
    )
    .fetch_all(&mut *relay)
    .await?;
    relay.commit().await?;

    for alert in alerts {
        if let Some(met) = cheapest(market, &release, &alert).await?
            && market.alerts_readable(UserId(alert.space_id)).await?
        {
            notify(market, &alert, &met).await?;
        }
    }
    Ok(())
}

/// The cheapest price on the newest day of the alert's product, when it meets the alert on
/// a day newer than the last one told of.
async fn cheapest(market: &Market, release: &str, alert: &Alert) -> Result<Option<Met>> {
    let met = sqlx::query_as!(
        Met,
        r#"SELECT date, vendor, price::text AS "price!" FROM prices
           WHERE release = $1 AND game_id = $2 AND product_id = $3 AND currency = $4
             AND ($5::text IS NULL OR finish = $5) AND ($6::text IS NULL OR vendor = $6)
             AND date = (SELECT max(date) FROM prices WHERE release = $1 AND game_id = $2 AND product_id = $3)
             AND price <= $7::text::numeric AND ($8::date IS NULL OR date > $8)
           ORDER BY price, vendor LIMIT 1"#,
        release,
        alert.game_id,
        alert.product_id,
        alert.currency,
        alert.finish,
        alert.vendor,
        alert.below,
        alert.noticed_on
    )
    .fetch_optional(market.inner.db.pool())
    .await?;
    Ok(met)
}

async fn notify(market: &Market, alert: &Alert, met: &Met) -> Result<()> {
    let told = Notice {
        kind: &kinds::PRICE_MET,
        payload: json!({
            "alert_id": alert.row_id, "game_id": alert.game_id, "product_id": alert.product_id,
            "vendor": met.vendor, "price": met.price, "currency": alert.currency, "date": met.date,
        }),
    };
    let mut relay = market.inner.relay.begin().await?;
    db::enter(&mut relay, AREA).await?;
    notice(&mut relay, UserId(alert.space_id), &told).await?;
    sqlx::query(
        "INSERT INTO alerts_noticed (space_id, alert_id, noticed_on) VALUES ($1, $2, $3) \
         ON CONFLICT (space_id, alert_id) DO UPDATE SET noticed_on = EXCLUDED.noticed_on",
    )
    .bind(alert.space_id)
    .bind(&alert.row_id)
    .bind(met.date)
    .execute(&mut *relay)
    .await?;
    relay.commit().await?;
    Ok(())
}
