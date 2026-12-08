//! What changes at an event, for its page to follow live.
//!
//! Each write records a change, numbered, in the transaction that makes it, and the channel
//! announces the number when that commits. The stream reads the changes the reader may see
//! after the last one it sent, so a stream opened again with `Last-Event-ID` hears first what
//! it missed. Writers to one event take turns from the change to their commit, so the changes
//! of an event commit in the order of their numbers and none is passed over.

use std::collections::VecDeque;
use std::pin::Pin;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use axum::response::sse::Event;
use futures_util::stream::{self as streams, Stream, StreamExt};
use riffle_service_channel as live;
use riffle_service_kernel::request::InPath;
use riffle_service_kernel::{Actor, Result};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{AREA, Events, event};

/// What changed at an event: the event itself, its registrations, a round's pairings, a
/// table's result, or a judge call at a table.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Change {
    Event,
    Registration,
    Pairing { round: i32 },
    Result { round: i32, table_no: i32 },
    JudgeCall { round: i32, table_no: i32 },
}

impl Change {
    /// Its kind, and the round and table it names.
    fn row(self) -> (&'static str, Option<i32>, Option<i32>) {
        match self {
            Self::Event => ("event", None, None),
            Self::Registration => ("registration", None, None),
            Self::Pairing { round } => ("pairing", Some(round), None),
            Self::Result { round, table_no } => ("result", Some(round), Some(table_no)),
            Self::JudgeCall { round, table_no } => ("judge_call", Some(round), Some(table_no)),
        }
    }
}

/// The topic an event's changes are announced under.
fn topic(event_id: Uuid) -> String {
    format!("events:{event_id}")
}

/// Record a change in the transaction that makes it, to be announced when that commits.
pub(crate) async fn record(tx: &mut PgConnection, event_id: Uuid, change: Change) -> Result<()> {
    let (kind, round, table_no) = change.row();
    // Held until the transaction ends, so the next change to this event is numbered after
    // this one commits or rolls back.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::uuid::text, 0))")
        .bind(event_id)
        .execute(&mut *tx)
        .await?;
    let number = sqlx::query_scalar!(r#"SELECT nextval('change_numbers') AS "number!""#)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO changes (number, event_id, kind, round, table_no) VALUES ($1, $2, $3, $4, $5)",
        number,
        event_id,
        kind,
        round,
        table_no
    )
    .execute(&mut *tx)
    .await?;
    riffle_service_channel::publish(tx, &topic(event_id), number).await?;
    Ok(())
}

/// A change as the stream reads it.
struct Changed {
    number: i64,
    kind: String,
    round: Option<i32>,
    table_no: Option<i32>,
}

impl Changed {
    /// The server-sent event: named by its kind, its id the change's number, and its data the
    /// round and table it names, if any.
    fn event(&self) -> Event {
        let mut place = serde_json::Map::new();
        if let Some(round) = self.round {
            place.insert("round".to_owned(), json!(round));
        }
        if let Some(table_no) = self.table_no {
            place.insert("table_no".to_owned(), json!(table_no));
        }
        Event::default()
            .event(&self.kind)
            .id(self.number.to_string())
            .data(serde_json::Value::Object(place).to_string())
    }
}

/// The changes to an event after a number that the reader may see, oldest first.
async fn changes_after(
    area: &Events,
    actor: &Actor,
    event_id: Uuid,
    after: i64,
) -> Result<Vec<Changed>> {
    let mut tx = area.reading(actor).await?;
    Ok(sqlx::query_as!(
        Changed,
        "SELECT number, kind, round, table_no FROM changes \
         WHERE event_id = $1 AND number > $2 ORDER BY number",
        event_id,
        after
    )
    .fetch_all(&mut *tx)
    .await?)
}

/// A stream being followed: who reads it, the last change sent, and the changes read and not
/// yet sent.
struct Following {
    area: Events,
    actor: Actor,
    event_id: Uuid,
    last: i64,
    heard: Pin<Box<dyn Stream<Item = i64> + Send>>,
    waiting: VecDeque<Changed>,
}

impl Following {
    /// The next event to send, or none once the stream cannot go on, which the client meets
    /// by opening it again from the last change it heard.
    async fn next(mut self) -> Option<(Event, Self)> {
        loop {
            if let Some(changed) = self.waiting.pop_front() {
                self.last = changed.number;
                return Some((changed.event(), self));
            }
            let number = self.heard.next().await?;
            if number > self.last {
                match changes_after(&self.area, &self.actor, self.event_id, self.last).await {
                    Ok(changes) => self.waiting.extend(changes),
                    Err(problem) => {
                        tracing::warn!(target: "riffle::events", code = problem.code, "an event's stream stopped");
                        return None;
                    }
                }
            }
        }
    }
}

/// What changes at an event the reader may see, as server-sent events, for its page to read
/// again what changed. The stream opens with `ready`, whose id is the change it follows on
/// from. Each change after it is named `event`, `registration`, `pairing`, `result`, or
/// `judge_call`, its id is the change's number, and its data names the round and the table
/// where there is one. A client that reconnects with `Last-Event-ID` hears first the changes
/// it missed. The reader hears of the tables if they play or organise, of the judge calls if
/// they judge or organise, and of the rest if they see the event.
#[utoipa::path(get, path = "/{event_id}/stream", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."),
        ("Last-Event-ID" = Option<i64>, Header, description = "The last change heard, to hear what came after it.")),
    responses((status = 200, content_type = "text/event-stream", body = String)))]
pub(crate) async fn stream(
    State(area): State<Events>,
    actor: Actor,
    headers: HeaderMap,
    InPath(event_id): InPath<Uuid>,
) -> Result<Response> {
    let since = live::last_heard(&headers)?;
    // Heard from before the start is read, so no change falls between the two.
    let heard = Box::pin(live::follow(
        area.inner.channel.as_ref(),
        AREA,
        &topic(event_id),
    )?);
    let mut tx = area.reading(&actor).await?;
    event(&mut tx, event_id).await?;
    let latest = sqlx::query_scalar!(
        r#"SELECT coalesce(max(number), 0) AS "latest!" FROM changes WHERE event_id = $1"#,
        event_id
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let (start, waiting) = match since {
        Some(since) => (
            since,
            changes_after(&area, &actor, event_id, since).await?.into(),
        ),
        None => (latest, VecDeque::new()),
    };
    let ready = Event::default()
        .event("ready")
        .id(start.to_string())
        .data("{}");
    let following = Following {
        area,
        actor,
        event_id,
        last: start,
        heard,
        waiting,
    };
    Ok(live::stream(
        streams::once(async move { ready }).chain(streams::unfold(following, Following::next)),
    ))
}
