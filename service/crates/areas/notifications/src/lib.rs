//! The notifications area: what a user is told.
//!
//! Every notice is written to the list the user reads in the app. A user may also ask for
//! a kind of notice by email, by push, or at a webhook of their own. The area depends on
//! accounts, for the address mail goes to; the areas that have something to say call
//! [`Notifications::notify`].

#![forbid(unsafe_code)]

pub mod outside;

use std::convert::Infallible;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use riffle_service_accounts::Accounts;
use riffle_service_channel::Channel;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{
    Actor, Database, Problem, Result, UserData, UserId, db, problem, secret,
};
use riffle_service_limits::Limiter;
use riffle_service_mail::{Mailer, Message};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use tokio_stream::{Stream, StreamExt};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use outside::{Outside, sign, webhook_address};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "notifications";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

const WEBHOOK_SECRET: &str = "whsec";

/// Something to tell a user.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// What it is about, such as `moderation.decision`. A client finds its words by this.
    pub kind: &'static str,
    /// The values the kind's words are filled with.
    pub payload: Value,
    /// The notice in a sentence of English, for the channels that carry prose.
    pub summary: String,
}

/// The notifications area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Notifications {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    accounts: Accounts,
    mailer: Arc<dyn Mailer>,
    outside: Option<Arc<dyn Outside>>,
    channel: Option<Channel>,
}

fn topic(user: UserId) -> String {
    format!("notifications.{user}")
}

impl Notifications {
    /// The area over a database. With no carrier for push and webhooks, subscriptions to
    /// those channels are refused; with no channel, the live stream is.
    pub fn new(
        database: &DatabaseSettings,
        accounts: Accounts,
        mailer: Arc<dyn Mailer>,
        outside: Option<Arc<dyn Outside>>,
        channel: Option<Channel>,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                accounts,
                mailer,
                outside,
                channel,
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/notifications`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(list_notices))
            .routes(routes!(read_notice))
            .routes(routes!(stream))
            .routes(routes!(list_subscriptions, subscribe))
            .routes(routes!(unsubscribe))
            .with_state(self.clone())
    }

    /// Tell a user something: in the app always, and by each other channel they asked for.
    /// A channel that fails is written down as failed and stops nothing else.
    pub async fn notify(&self, user: UserId, notice: &Notice) -> Result<()> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let delivery = record(&mut tx, user, notice, "in_app", true).await?;
        riffle_service_channel::publish(&mut tx, &topic(user), delivery).await?;
        let subscriptions = sqlx::query!(
            "SELECT channel, endpoint, secret FROM subscriptions WHERE user_id = $1 AND kind IN ($2, '*')",
            user.0,
            notice.kind
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        for subscription in subscriptions {
            let sent = self
                .carry(
                    user,
                    notice,
                    &subscription.channel,
                    subscription.endpoint.as_deref(),
                    subscription.secret.as_deref(),
                )
                .await;
            if let Err(problem) = &sent {
                tracing::warn!(target: "riffle::notifications", code = problem.code, channel = subscription.channel);
            }
            let mut tx = self.inner.db.acting(user, user.into()).await?;
            record(&mut tx, user, notice, &subscription.channel, sent.is_ok()).await?;
            tx.commit().await?;
        }
        Ok(())
    }

    async fn carry(
        &self,
        user: UserId,
        notice: &Notice,
        channel: &str,
        endpoint: Option<&str>,
        webhook_secret: Option<&str>,
    ) -> Result<()> {
        let unavailable = || Problem::internal("a subscription outlived its carrier");
        match (channel, endpoint, webhook_secret) {
            ("email", ..) => {
                let Some(to) = self.inner.accounts.email(user).await? else {
                    return Ok(());
                };
                let message = Message {
                    to,
                    subject: "A notice from Riffle".to_owned(),
                    text: notice.summary.clone(),
                };
                self.inner.mailer.send(message).await
            }
            ("push", Some(token), _) => {
                let outside = self.inner.outside.as_ref().ok_or_else(unavailable)?;
                outside.push(token, notice.kind, &notice.summary).await
            }
            ("webhook", Some(address), Some(webhook_secret)) => {
                let outside = self.inner.outside.as_ref().ok_or_else(unavailable)?;
                let body = serde_json::json!({ "kind": notice.kind, "payload": notice.payload })
                    .to_string();
                let signature = sign(
                    webhook_secret,
                    OffsetDateTime::now_utc().unix_timestamp(),
                    &body,
                );
                outside
                    .post(&webhook_address(address)?, &signature, &body)
                    .await
            }
            _ => Err(unavailable()),
        }
    }
}

async fn record(
    tx: &mut PgConnection,
    user: UserId,
    notice: &Notice,
    channel: &str,
    delivered: bool,
) -> Result<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO deliveries (user_id, kind, payload, channel, state) VALUES ($1, $2, $3, $4, $5) \
         RETURNING delivery_id",
        user.0,
        notice.kind,
        notice.payload,
        channel,
        if delivered { "delivered" } else { "failed" }
    )
    .fetch_one(tx)
    .await?)
}

/// One notice in the list a user reads.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NoticeView {
    pub delivery_id: i64,
    pub kind: String,
    #[schema(value_type = Object)]
    pub payload: Value,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub read_at: Option<OffsetDateTime>,
}

/// A channel to add for a kind of notice.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewSubscription {
    /// The kind of notice, or `*` for every kind.
    pub kind: String,
    /// `email`, `push`, or `webhook`.
    pub channel: String,
    /// A push token, or a webhook's HTTPS address. Not given for email.
    pub endpoint: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SubscriptionView {
    pub subscription_id: Uuid,
    pub kind: String,
    pub channel: String,
    pub endpoint: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// For a new webhook only, and only once: what its deliveries are signed with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

/// The user's notices, newest first.
#[utoipa::path(
    get,
    path = "/",
    tag = "notifications",
    params(PageRequest),
    responses((status = 200, body = Page<NoticeView>))
)]
async fn list_notices(
    State(area): State<Notifications>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<NoticeView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let notices = sqlx::query_as!(
        NoticeView,
        "SELECT delivery_id, kind, payload, created_at, read_at FROM deliveries \
         WHERE user_id = $1 AND channel = 'in_app' AND ($2::bigint IS NULL OR delivery_id < $2) \
         ORDER BY delivery_id DESC LIMIT $3",
        actor.user.0,
        page.after::<i64>()?,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(notices, page.size(), |notice| {
        notice.delivery_id
    })))
}

/// Mark a notice as read.
#[utoipa::path(
    post,
    path = "/{delivery_id}/read",
    tag = "notifications",
    params(("delivery_id" = i64, Path, description = "The notice.")),
    responses((status = 204))
)]
async fn read_notice(
    State(area): State<Notifications>,
    actor: Actor,
    InPath(delivery_id): InPath<i64>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let read = sqlx::query!(
        "UPDATE deliveries SET read_at = coalesce(read_at, now()) WHERE delivery_id = $1 AND channel = 'in_app'",
        delivery_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if read.rows_affected() == 0 {
        Err(Problem::not_found())
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

/// New notices as they arrive, as server-sent events. Each event is named `notice` and
/// carries the notice's id; the notice itself is read from the list.
#[utoipa::path(
    get,
    path = "/stream",
    tag = "notifications",
    responses((status = 200, content_type = "text/event-stream", body = String))
)]
async fn stream(
    State(area): State<Notifications>,
    actor: Actor,
) -> Result<Sse<impl Stream<Item = std::result::Result<Event, Infallible>>>> {
    let channel = area.inner.channel.as_ref().ok_or_else(|| {
        Problem::unavailable(
            "notifications.stream_unavailable",
            "There is no live stream.",
        )
    })?;
    let events = channel
        .subscribe(&topic(actor.user))
        .map(|delivery| Ok(Event::default().event("notice").data(delivery.to_string())));
    Ok(Sse::new(events).keep_alive(KeepAlive::default()))
}

/// The channels the user asked for.
#[utoipa::path(
    get,
    path = "/subscriptions",
    tag = "notifications",
    responses((status = 200, body = [SubscriptionView]))
)]
async fn list_subscriptions(
    State(area): State<Notifications>,
    actor: Actor,
) -> Result<Json<Vec<SubscriptionView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let subscriptions = sqlx::query_as!(
        SubscriptionView,
        r#"SELECT subscription_id, kind, channel, endpoint, created_at, NULL::text AS secret
           FROM subscriptions WHERE user_id = $1 ORDER BY subscription_id"#,
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(subscriptions))
}

fn is_kind(kind: &str) -> bool {
    kind == "*"
        || (kind.len() <= 64
            && kind.split('.').count() == 2
            && kind.split('.').all(|part| {
                !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c == '_')
            }))
}

/// Ask for a kind of notice by another channel.
#[utoipa::path(
    post,
    path = "/subscriptions",
    tag = "notifications",
    request_body = NewSubscription,
    responses((status = 201, body = SubscriptionView))
)]
async fn subscribe(
    State(area): State<Notifications>,
    actor: Actor,
    Body(body): Body<NewSubscription>,
) -> Result<Response> {
    let malformed = |field: &str| {
        Problem::invalid(
            "request.field_malformed",
            "A field is not in the form it must take.",
        )
        .with("field", field)
    };
    if !is_kind(&body.kind) {
        return Err(malformed("kind"));
    }
    let carried = area.inner.outside.is_some();
    let (endpoint, webhook_secret) = match (body.channel.as_str(), body.endpoint.as_deref()) {
        ("email", None) => (None, None),
        ("push", Some(token)) if carried && !token.is_empty() && token.len() <= 512 => {
            (Some(token.to_owned()), None)
        }
        ("webhook", Some(address)) if carried => (
            Some(webhook_address(address)?.to_string()),
            Some(secret::generate(WEBHOOK_SECRET)),
        ),
        ("push" | "webhook", Some(_)) => {
            return Err(Problem::invalid(
                "notifications.channel_unavailable",
                "This channel is not available yet.",
            ));
        }
        ("email" | "push" | "webhook", _) => return Err(malformed("endpoint")),
        _ => return Err(malformed("channel")),
    };
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let added = sqlx::query_as!(
        SubscriptionView,
        "INSERT INTO subscriptions (subscription_id, user_id, kind, channel, endpoint, secret) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING subscription_id, kind, channel, endpoint, created_at, secret",
        Uuid::now_v7(),
        actor.user.0,
        body.kind,
        body.channel,
        endpoint,
        webhook_secret
    )
    .fetch_one(&mut *tx)
    .await;
    if added.as_ref().is_err_and(problem::is_unique_violation) {
        return Err(Problem::conflict(
            "notifications.subscribed",
            "This channel is already asked for.",
        ));
    }
    let added = added?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(added)).into_response())
}

/// Stop a channel.
#[utoipa::path(
    delete,
    path = "/subscriptions/{subscription_id}",
    tag = "notifications",
    params(("subscription_id" = Uuid, Path, description = "The subscription.")),
    responses((status = 204))
)]
async fn unsubscribe(
    State(area): State<Notifications>,
    actor: Actor,
    InPath(subscription_id): InPath<Uuid>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let removed = sqlx::query!(
        "DELETE FROM subscriptions WHERE subscription_id = $1",
        subscription_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if removed.rows_affected() == 0 {
        Err(Problem::not_found())
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

#[async_trait]
impl UserData for Notifications {
    fn area(&self) -> &'static str {
        AREA
    }

    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'subscriptions', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'channel', channel,
                        'endpoint', endpoint, 'created_at', created_at)), '[]')
                    FROM subscriptions WHERE user_id = $1),
                'deliveries', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'payload', payload,
                        'channel', channel, 'state', state, 'created_at', created_at, 'read_at', read_at)), '[]')
                    FROM deliveries WHERE user_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        Ok(db::delete_owned(erasure, &["subscriptions", "deliveries"], user).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_an_area_and_a_name_or_every_kind() {
        for kind in ["*", "moderation.decision", "social.followed"] {
            assert!(is_kind(kind), "{kind}");
        }
        for kind in [
            "",
            "moderation",
            "a.b.c",
            "Moderation.Decision",
            "moderation.",
        ] {
            assert!(!is_kind(kind), "{kind}");
        }
    }
}
