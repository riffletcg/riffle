//! The market area: prices and their history, a product's or several at once, from the data
//! release, and the price alerts a person's devices sync.
//!
//! Prices are read from the release being served, never fetched by the service. Each price
//! is shown with its vendor's attribution, and with a disclosure where Riffle may be paid
//! for a purchase through the vendor's link. Amounts are decimal strings, as the release
//! gives them, so no price is rounded on its way out. An alert is told through notifications
//! when a release that is loaded meets it, and only while its owner lets the service read it.
//! The area also counts, by day and with no one's name, the price links people follow.

#![forbid(unsafe_code)]

mod alerts;
mod clicks;
mod prices;

use std::sync::Arc;

use async_trait::async_trait;
use riffle_service_changes::{Consents, Synced};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::{Database, Result, SpaceId, UserData, UserId, Wired, db};
use riffle_service_limits::Limiter;
use riffle_service_notifications::Notifications;
use riffle_service_releases::{self as releases, Bucket, Dataset, LATEST, Loaded, Table};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use clicks::Followed;
pub use prices::{Histories, History, Price, Prices, ProductHistory, SellPrice};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "market";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The market dataset of the releases.
pub const MARKET: Dataset = Dataset {
    name: "market",
    channel: LATEST,
    area: AREA,
    tables: &[
        Table::plain("currencies"),
        Table::plain("vendors"),
        Table::plain("prices"),
        Table::plain("rates"),
    ],
};

/// The alerts a person waits on.
pub const PRICE_ALERTS: &str = "price_alerts";

const ENTITIES: &[&str] = &[PRICE_ALERTS];

/// The market area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Market {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    load: Database,
    relay: Database,
    /// Whether a person still lets the service read their alerts.
    consents: Wired<dyn Consents>,
}

impl Market {
    /// The area over a database. Notifications are no longer used: a met alert is told
    /// through the area's outbox, in the transaction that records it. The parameter goes
    /// once the binary stops passing it.
    pub fn new(
        database: &DatabaseSettings,
        _notifications: Notifications,
    ) -> std::result::Result<Self, String> {
        let connect = |role: &str| {
            Database::connect(database, role).map_err(|error| format!("{role}: {error}"))
        };
        Ok(Self {
            inner: Arc::new(Inner {
                db: connect(&db::runtime_role(AREA))?,
                load: connect(db::RELEASE_LOAD)?,
                relay: connect(db::RELAY)?,
                consents: Wired::new(),
            }),
        })
    }

    /// Hand over what answers whether a person lets the service read a kind of their rows,
    /// which an alert's owner is asked again just before it is told. The binary calls this
    /// once; unwired, no alert is told.
    pub fn wire_consents(&self, consents: Arc<dyn Consents>) {
        self.inner.consents.set(&[consents]);
    }

    /// Whether a person still lets the service read their alerts.
    async fn alerts_readable(&self, user: UserId) -> Result<bool> {
        match self.inner.consents.get().first() {
            Some(consents) => consents.readable(user, PRICE_ALERTS).await,
            None => Ok(false),
        }
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/market`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(prices::read_prices))
            .routes(routes!(prices::read_history))
            .routes(routes!(prices::read_histories))
            .routes(routes!(clicks::count))
            .with_state(self.clone())
    }

    /// The market release being served, or a refusal saying none is loaded yet.
    pub async fn served(&self) -> Result<String> {
        releases::served(self.inner.db.pool(), &MARKET).await
    }

    /// Load a version of the market dataset from a bucket of releases and serve it, then tell
    /// everyone whose alert its prices meet. With no version named, the latest is loaded.
    pub async fn load(&self, bucket: &Bucket, version: Option<&str>) -> Result<Loaded> {
        let loaded = releases::load(&self.inner.load, &MARKET, bucket, version).await?;
        alerts::tell(self).await?;
        Ok(loaded)
    }
}

#[async_trait]
impl Synced for Market {
    fn area(&self) -> &'static str {
        AREA
    }

    fn entities(&self) -> &'static [&'static str] {
        ENTITIES
    }

    fn database(&self) -> &Database {
        &self.inner.db
    }
}

#[async_trait]
impl UserData for Market {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The user's alerts, sealed ones as their ciphertext, and the days they were told of.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'price_alerts', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM price_alerts r),
                'alerts_noticed', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY alert_id), '[]')
                    FROM alerts_noticed r)
            ) AS "exported!""#
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        let tables = ["alerts_noticed", PRICE_ALERTS];
        riffle_service_changes::erase(erasure, SpaceId::from(user), &tables).await
    }
}
