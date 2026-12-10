//! The outbox: what a change asks of the rest of the service.
//!
//! An area never acts on another area's change inside the request that made it. It writes an
//! event into its own outbox in the same transaction as the change, so the two commit or fail
//! together, and a relay later hands each event to every consumer. A copy of the service
//! stopped after the commit loses nothing: the event is still in the table.
//!
//! Delivery is at least once, so every consumer must do nothing new when it sees an event
//! again. A relay holds an event only while it hands it over, for at most [`Schedule::lease`],
//! and never inside an open transaction. Any number of copies may relay at once: each user's
//! events in an area arrive in the order they were written, and an event that fails holds
//! back only the later events about the same user. A failed event is tried again after a
//! wait that doubles each time, and after [`Schedule::attempts`] failures it is set aside in
//! `outbox_dead`.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use riffle_service_kernel::{Database, Problem, UserId, db};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgConnection;
use time::OffsetDateTime;
use tracing::Instrument;
use uuid::Uuid;

/// The SQL that defines `kernel.install_outbox()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// How many events one pass takes from one area.
const BATCH: i64 = 100;

/// Something that happened in an area.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The area the event happened in.
    pub area: &'static str,
    /// Unique to the event, so a consumer can tell a second delivery from a second event.
    pub event_id: Uuid,
    /// What happened, such as `consent.revoked`.
    pub kind: String,
    /// Whose data the event is about, if it is one person's.
    pub user_id: Option<Uuid>,
    /// What the area said about it, in the form the kind defines.
    pub payload: Value,
    /// When the change that wrote it committed.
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

    /// Act on an event, or ignore it. An error keeps the event in the outbox, and it is
    /// handed to every consumer again after a wait.
    async fn consume(&self, event: &Event) -> Result<(), Problem>;
}

/// How patient a relay is with an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    /// How long a relay holds an event it is handing over. Longer than any one hand-over
    /// takes, since another relay takes the event once it passes.
    pub lease: Duration,
    /// The wait after the first failure. Each later failure doubles it.
    pub first_wait: Duration,
    /// How many failures set an event aside.
    pub attempts: u32,
}

impl Default for Schedule {
    /// Eight attempts over about an hour: waits of 30 seconds, then 1, 2, 4, 8, 16, and 32
    /// minutes.
    fn default() -> Self {
        Self {
            lease: Duration::from_secs(300),
            first_wait: Duration::from_secs(30),
            attempts: 8,
        }
    }
}

impl Schedule {
    /// The wait after an event's given number of failures.
    pub fn wait_after(&self, failures: u32) -> Duration {
        let doublings = failures.saturating_sub(1).min(16);
        self.first_wait.saturating_mul(1 << doublings)
    }
}

/// An event a relay has taken, with what it needs to settle it.
struct Taken {
    sequence: i64,
    attempts: i32,
    event: Event,
}

/// Hands every area's events to every consumer.
pub struct Relay {
    database: Database,
    areas: Vec<&'static str>,
    consumers: Vec<Arc<dyn Consumer>>,
    schedule: Schedule,
}

impl Relay {
    /// A relay over the given areas' outboxes, on the default schedule. The database is the
    /// relay role's.
    pub fn new(
        database: Database,
        areas: Vec<&'static str>,
        consumers: Vec<Arc<dyn Consumer>>,
    ) -> Self {
        Self {
            database,
            areas,
            consumers,
            schedule: Schedule::default(),
        }
    }

    /// The same relay on another schedule.
    pub fn with_schedule(self, schedule: Schedule) -> Self {
        Self { schedule, ..self }
    }

    /// Deliver what is due, and say how many events were delivered. One pass takes at most
    /// one event per user and area, so a caller that wants everything calls it until it
    /// says none.
    pub async fn deliver(&self) -> sqlx::Result<usize> {
        let mut delivered = 0;
        for area in &self.areas {
            delivered += self.deliver_area(area).await?;
        }
        Ok(delivered)
    }

    /// How long the oldest undelivered event has waited.
    pub async fn oldest(&self) -> sqlx::Result<Option<time::Duration>> {
        let mut oldest: Option<OffsetDateTime> = None;
        for area in &self.areas {
            let mut tx = self.entered(area).await?;
            let created: Option<OffsetDateTime> =
                sqlx::query_scalar("SELECT min(created_at) FROM outbox")
                    .fetch_one(&mut *tx)
                    .await?;
            oldest = [oldest, created].into_iter().flatten().min();
        }
        Ok(oldest.map(|created| OffsetDateTime::now_utc() - created))
    }

    async fn entered(&self, area: &str) -> sqlx::Result<db::Tx> {
        let mut tx = self.database.begin().await?;
        db::enter(&mut tx, area).await?;
        Ok(tx)
    }

    async fn deliver_area(&self, area: &'static str) -> sqlx::Result<usize> {
        let mut delivered = 0;
        for taken in self.take(area).await? {
            let delivery = tracing::info_span!(
                target: "riffle::relay",
                "relay.deliver",
                otel.kind = "consumer",
                riffle.area = area,
                riffle.event = taken.event.kind,
            );
            match self.consumed(&taken.event).instrument(delivery).await {
                Ok(()) => {
                    let mut tx = self.entered(area).await?;
                    sqlx::query("DELETE FROM outbox WHERE sequence = $1")
                        .bind(taken.sequence)
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await?;
                    delivered += 1;
                }
                Err(problem) => self.failed(area, &taken, &problem).await?,
            }
        }
        Ok(delivered)
    }

    /// Take the oldest due event of each user that no other relay holds, and hold them for
    /// the lease. The transaction ends before anything is handed over.
    async fn take(&self, area: &'static str) -> sqlx::Result<Vec<Taken>> {
        let mut tx = self.entered(area).await?;
        // A relay that loses the race for a row sees it held when the row is checked again,
        // and leaves it.
        let mut taken: Vec<Taken> =
            sqlx::query_as::<_, (i64, i32, Uuid, String, Option<Uuid>, Value, OffsetDateTime)>(
                "UPDATE outbox SET taken_until = now() + make_interval(secs => $2) \
             WHERE sequence IN ( \
                 SELECT sequence FROM ( \
                     SELECT DISTINCT ON (user_id) sequence, due_at, taken_until FROM outbox \
                     ORDER BY user_id, sequence \
                 ) AS oldest \
                 WHERE due_at <= now() AND (taken_until IS NULL OR taken_until < now()) \
                 ORDER BY sequence LIMIT $1 \
             ) AND (taken_until IS NULL OR taken_until < now()) \
             RETURNING sequence, attempts, event_id, kind, user_id, payload, created_at",
            )
            .bind(BATCH)
            .bind(self.schedule.lease.as_secs_f64())
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(
                |(sequence, attempts, event_id, kind, user_id, payload, created_at)| Taken {
                    sequence,
                    attempts,
                    event: Event {
                        area,
                        event_id,
                        kind,
                        user_id,
                        payload,
                        created_at,
                    },
                },
            )
            .collect();
        tx.commit().await?;
        taken.sort_by_key(|taken| taken.sequence);
        Ok(taken)
    }

    /// Hand an event to every consumer, stopping at the first that fails.
    async fn consumed(&self, event: &Event) -> Result<(), Problem> {
        for consumer in &self.consumers {
            if let Err(problem) = consumer.consume(event).await {
                tracing::warn!(
                    consumer = consumer.name(),
                    area = event.area,
                    kind = event.kind,
                    code = problem.code,
                    "an event was not consumed and will be delivered again"
                );
                return Err(problem);
            }
        }
        Ok(())
    }

    /// Count a failure: wait longer before the next attempt, or set the event aside.
    async fn failed(&self, area: &str, taken: &Taken, problem: &Problem) -> sqlx::Result<()> {
        let failures = u32::try_from(taken.attempts).unwrap_or(0) + 1;
        let mut tx = self.entered(area).await?;
        if failures >= self.schedule.attempts {
            tracing::error!(
                area,
                kind = taken.event.kind,
                event_id = %taken.event.event_id,
                code = problem.code,
                "an event failed every attempt and is set aside"
            );
            sqlx::query(
                "WITH dead AS (DELETE FROM outbox WHERE sequence = $1 \
                     RETURNING event_id, kind, user_id, payload, created_at) \
                 INSERT INTO outbox_dead (event_id, kind, user_id, payload, created_at, attempts, failure) \
                 SELECT event_id, kind, user_id, payload, created_at, $2, $3 FROM dead \
                 ON CONFLICT (event_id) DO NOTHING",
            )
            .bind(taken.sequence)
            .bind(i32::try_from(failures).unwrap_or(i32::MAX))
            .bind(&problem.code)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE outbox SET attempts = $2, taken_until = NULL, \
                 due_at = now() + make_interval(secs => $3) WHERE sequence = $1",
            )
            .bind(taken.sequence)
            .bind(i32::try_from(failures).unwrap_or(i32::MAX))
            .bind(self.schedule.wait_after(failures).as_secs_f64())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_with_each_failure_and_never_overflows() {
        let schedule = Schedule::default();
        let waits: Vec<u64> = (1..=8)
            .map(|failures| schedule.wait_after(failures).as_secs())
            .collect();
        assert_eq!(waits, [30, 60, 120, 240, 480, 960, 1920, 3840]);
        assert_eq!(schedule.wait_after(0), schedule.first_wait);
        assert!(schedule.wait_after(u32::MAX) >= schedule.wait_after(17));
    }
}
