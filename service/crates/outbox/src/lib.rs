//! The outbox: what a change asks of the rest of the service.
//!
//! An area never acts on another area's change inside the request that made it. It writes an
//! event into its own outbox in the same transaction as the change, so the two commit or fail
//! together, and one relay later hands each event to every consumer. A copy of the service
//! stopped after the commit loses nothing: the event is still in the table. Delivery is at
//! least once, so every consumer must do nothing new when it sees an event again.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use riffle_service_kernel::{Database, Problem, UserId, db};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

/// The SQL that defines `kernel.install_outbox()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// How many events one pass takes from one area.
const BATCH: i64 = 100;

/// Something that happened in an area.
#[derive(Clone, Debug, PartialEq, sqlx::FromRow)]
pub struct Event {
    /// The area the event happened in.
    #[sqlx(skip)]
    pub area: &'static str,
    /// Unique to the event, so a consumer can tell a second delivery from a second event.
    pub event_id: Uuid,
    /// What happened, such as `consent.revoked`.
    pub kind: String,
    /// Whose data the event is about, if it is one person's.
    pub user_id: Option<Uuid>,
    pub payload: Value,
    pub created_at: OffsetDateTime,
}

impl Event {
    /// Whether the event is this kind in this area.
    pub fn is(&self, area: &str, kind: &str) -> bool {
        self.area == area && self.kind == kind
    }
}

/// Write an event into the outbox of the area whose transaction this is.
pub async fn publish(
    tx: &mut PgConnection,
    kind: &str,
    user: Option<UserId>,
    payload: &impl Serialize,
) -> sqlx::Result<()> {
    let payload = serde_json::to_value(payload).expect("an event's payload is plain data");
    sqlx::query("INSERT INTO outbox (event_id, kind, user_id, payload) VALUES ($1, $2, $3, $4)")
        .bind(Uuid::now_v7())
        .bind(kind)
        .bind(user.map(|user| user.0))
        .bind(payload)
        .execute(tx)
        .await?;
    Ok(())
}

/// Something that acts on events.
#[async_trait]
pub trait Consumer: Send + Sync {
    /// The consumer's name, for the log.
    fn name(&self) -> &'static str;

    /// Act on an event, or ignore it. An error keeps the event in the outbox, and it and
    /// everything after it in its area are delivered again later.
    async fn consume(&self, event: &Event) -> Result<(), Problem>;
}

/// Hands every area's events to every consumer, in each area's order.
pub struct Relay {
    database: Database,
    areas: Vec<&'static str>,
    consumers: Vec<Arc<dyn Consumer>>,
}

impl Relay {
    /// A relay over the given areas' outboxes. The database is the relay role's.
    pub fn new(
        database: Database,
        areas: Vec<&'static str>,
        consumers: Vec<Arc<dyn Consumer>>,
    ) -> Self {
        Self {
            database,
            areas,
            consumers,
        }
    }

    /// Deliver what is waiting, and say how many events were delivered.
    pub async fn deliver(&self) -> sqlx::Result<usize> {
        let mut delivered = 0;
        for area in &self.areas {
            delivered += self.deliver_area(area).await?;
        }
        Ok(delivered)
    }

    /// Deliver until told to stop, resting briefly whenever nothing is waiting.
    pub async fn run(&self, idle: Duration) {
        loop {
            match self.deliver().await {
                Ok(0) => tokio::time::sleep(idle).await,
                Ok(_) => {}
                Err(error) => {
                    tracing::error!(%error, "the relay could not read an outbox");
                    tokio::time::sleep(idle).await;
                }
            }
        }
    }

    /// How long the oldest undelivered event has waited.
    pub async fn oldest(&self) -> sqlx::Result<Option<time::Duration>> {
        let mut oldest: Option<OffsetDateTime> = None;
        for area in &self.areas {
            let mut tx = self.database.begin().await?;
            db::enter(&mut tx, area).await?;
            let created: Option<OffsetDateTime> =
                sqlx::query_scalar("SELECT min(created_at) FROM outbox")
                    .fetch_one(&mut *tx)
                    .await?;
            oldest = [oldest, created].into_iter().flatten().min();
        }
        Ok(oldest.map(|created| OffsetDateTime::now_utc() - created))
    }

    async fn deliver_area(&self, area: &'static str) -> sqlx::Result<usize> {
        let mut tx = self.database.begin().await?;
        db::enter(&mut tx, area).await?;
        // Rows another copy's relay holds are skipped, so two relays never deliver one event
        // at the same moment.
        let events: Vec<(i64, Event)> =
            sqlx::query_as::<_, (i64, Uuid, String, Option<Uuid>, Value, OffsetDateTime)>(
                "SELECT sequence, event_id, kind, user_id, payload, created_at FROM outbox \
             ORDER BY sequence LIMIT $1 FOR UPDATE SKIP LOCKED",
            )
            .bind(BATCH)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(sequence, event_id, kind, user_id, payload, created_at)| {
                (
                    sequence,
                    Event {
                        area,
                        event_id,
                        kind,
                        user_id,
                        payload,
                        created_at,
                    },
                )
            })
            .collect();

        let mut delivered = 0;
        for (sequence, event) in &events {
            if !self.consumed(event).await {
                break;
            }
            sqlx::query("DELETE FROM outbox WHERE sequence = $1")
                .bind(sequence)
                .execute(&mut *tx)
                .await?;
            delivered += 1;
        }
        tx.commit().await?;
        Ok(delivered)
    }

    async fn consumed(&self, event: &Event) -> bool {
        for consumer in &self.consumers {
            if let Err(problem) = consumer.consume(event).await {
                tracing::warn!(
                    consumer = consumer.name(),
                    area = event.area,
                    kind = event.kind,
                    code = problem.code,
                    "an event was not consumed and will be delivered again"
                );
                return false;
            }
        }
        true
    }
}
