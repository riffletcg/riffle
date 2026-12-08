//! Live updates to connected clients.
//!
//! A message says only that a topic has reached a number: a client that hears it asks for
//! what is new since the number it last saw. The durable copy is always a table, so a missed
//! message costs nothing but a moment. Messages travel through Postgres's own notifications
//! at the start, on one connection per copy of the service.
//!
//! An area's live stream is built from [`follow`], which subscribes to its topic, and
//! [`stream`], which sends what it makes of the numbers as server-sent events; a client that
//! reconnects says what it last heard in `Last-Event-ID`, which [`last_heard`] reads.

#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::time::Duration;

use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::db::Settings;
use riffle_service_kernel::{Problem, Result};
use sqlx::PgConnection;
use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

const NOTIFICATION: &str = "riffle_channel";

/// A topic has reached a number.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// What the number counts, such as one user's notices.
    pub topic: String,
    /// The newest number the topic has reached.
    pub number: i64,
}

/// Announce, when the transaction commits, that a topic has reached a number.
pub async fn publish(tx: &mut PgConnection, topic: &str, number: i64) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(NOTIFICATION)
        .bind(format!("{number} {topic}"))
        .execute(tx)
        .await?;
    Ok(())
}

/// The messages this copy of the service hears.
#[derive(Clone)]
pub struct Channel {
    heard: broadcast::Sender<Message>,
}

impl Channel {
    /// Listen on a connection of its own as the given role, and keep listening: a lost
    /// connection is opened again.
    pub async fn listen(settings: &Settings, role: &str) -> std::result::Result<Self, sqlx::Error> {
        let options = settings.options(role).map_err(sqlx::Error::Io)?;
        let mut listener = PgListener::connect_with(
            &sqlx::postgres::PgPoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await?,
        )
        .await?;
        listener.listen(NOTIFICATION).await?;

        let (heard, _) = broadcast::channel(1024);
        let sender = heard.clone();
        tokio::spawn(async move {
            loop {
                match listener.recv().await {
                    Ok(notification) => {
                        if let Some(message) = parse(notification.payload()) {
                            // Nobody listening is not an error: the message is only a hint.
                            let _ = sender.send(message);
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "the live-update connection dropped and is opened again");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        });
        Ok(Self { heard })
    }

    /// The numbers one topic reaches from now on.
    pub fn subscribe(&self, topic: &str) -> impl Stream<Item = i64> + Send + 'static + use<> {
        let topic = topic.to_owned();
        BroadcastStream::new(self.heard.subscribe()).filter_map(move |message| match message {
            Ok(message) if message.topic == topic => Some(message.number),
            _ => None,
        })
    }
}

/// The numbers a topic reaches from now on, for an area's live stream, or the area's refusal
/// `<area>.stream_unavailable` when this copy of the service has no channel.
pub fn follow(
    channel: Option<&Channel>,
    area: &str,
    topic: &str,
) -> Result<impl Stream<Item = i64> + Send + 'static + use<>> {
    let channel = channel.ok_or_else(|| {
        Problem::unavailable(
            &format!("{area}.stream_unavailable"),
            "There is no live stream.",
        )
    })?;
    Ok(channel.subscribe(topic))
}

/// The answer that sends events as they come, as server-sent events, with a comment whenever
/// nothing else has been sent for a while so that no proxy closes a quiet stream.
pub fn stream(events: impl Stream<Item = Event> + Send + 'static) -> Response {
    Sse::new(events.map(Ok::<_, Infallible>))
        .keep_alive(KeepAlive::default())
        .into_response()
}

/// The id of the last event a client heard, from the `Last-Event-ID` it sends when it
/// reconnects: a number not below zero.
pub fn last_heard(headers: &HeaderMap) -> Result<Option<i64>> {
    headers
        .get("last-event-id")
        .map(|value| {
            value
                .to_str()
                .ok()
                .and_then(|value| value.trim().parse::<i64>().ok())
                .filter(|number| *number >= 0)
                .ok_or_else(|| Problem::field_malformed("Last-Event-ID"))
        })
        .transpose()
}

fn parse(payload: &str) -> Option<Message> {
    let (number, topic) = payload.split_once(' ')?;
    Some(Message {
        topic: topic.to_owned(),
        number: number.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn the_last_event_heard_is_a_number_not_below_zero() {
        let mut headers = HeaderMap::new();
        assert_eq!(last_heard(&headers).unwrap(), None);
        headers.insert("last-event-id", HeaderValue::from_static("42"));
        assert_eq!(last_heard(&headers).unwrap(), Some(42));
        for malformed in ["-1", "forty", ""] {
            headers.insert("last-event-id", HeaderValue::from_static(malformed));
            assert_eq!(
                last_heard(&headers).unwrap_err().code,
                "request.field_malformed"
            );
        }
    }

    #[test]
    fn without_a_channel_a_stream_is_refused_in_the_area_s_name() {
        let refused = follow(None, "sync", "sync:0193").err().unwrap();
        assert_eq!(refused.code, "sync.stream_unavailable");
        assert_eq!(refused.status, 503);
    }

    #[test]
    fn a_message_is_a_number_and_a_topic() {
        let message = parse("42 notifications:0193").unwrap();
        assert_eq!(
            message,
            Message {
                topic: "notifications:0193".to_owned(),
                number: 42
            }
        );
        assert_eq!(parse("not-a-number topic"), None);
    }
}
