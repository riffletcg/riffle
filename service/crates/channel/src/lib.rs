//! Live updates to connected clients.
//!
//! A message says only that a topic has reached a number: a client that hears it asks for
//! what is new since the number it last saw. The durable copy is always a table, so a missed
//! message costs nothing but a moment. Messages travel through Postgres's own notifications
//! at the start, on one connection per copy of the service.

#![forbid(unsafe_code)]

use std::time::Duration;

use riffle_service_kernel::db::Settings;
use sqlx::PgConnection;
use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

const NOTIFICATION: &str = "riffle_channel";

/// A topic has reached a number.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub topic: String,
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
    pub async fn listen(settings: &Settings, role: &str) -> Result<Self, sqlx::Error> {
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

fn parse(payload: &str) -> Option<Message> {
    let (number, topic) = payload.split_once(' ')?;
    Some(Message {
        topic: topic.to_owned(),
        number: number.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
