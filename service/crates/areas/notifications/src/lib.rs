//! The notifications area: what a user is told.
//!
//! Every notice is written to the list the user reads in the app. A user may also ask for
//! a kind of notice by email, by push, or at a webhook of their own. The area depends on
//! accounts, for the address mail goes to.
//!
//! An area with something to say writes it with [`notice`] in the transaction that makes
//! its change, so a notice is told when the change commits and never when it rolls back.
//! The accounts area, which this area depends on and so cannot call, says it in an outbox
//! event of its own, which this area tells as a notice: a verified claim of a handle taken by
//! someone else's ([`riffle_service_accounts::HANDLE_TAKEN`]).
//! The relay hands it to this area as an outbox event, and the area lists it and carries it
//! by every channel the user asked for. Delivery is at least once, so each delivery
//! remembers the event it came from: an event heard again lists nothing twice and carries
//! again only what failed. A channel that failed makes the event fail, and the relay tries
//! it again later.

#![forbid(unsafe_code)]

pub mod kinds;
pub mod outside;
mod push;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response};
use riffle_service_accounts::Accounts;
use riffle_service_channel::{self as live, Channel};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{
    Actor, Database, Problem, Result, UserData, UserId, db, problem, secret,
};
use riffle_service_limits::Limiter;
use riffle_service_mail::{Mailer, Message};
use riffle_service_outbox::{Consumer, Event as Relayed};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use tokio_stream::StreamExt;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use kinds::Kind;
use outside::{ENDPOINT_MOST, GONE, Outside, sign, webhook_address};
use push::Subscription;

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "notifications";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

const WEBHOOK_SECRET: &str = "whsec";

/// The kind of outbox event a notice travels as.
pub const NOTICE: &str = "notifications.notice";

/// Something to tell a user.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// What it is about. A client finds its words by the kind's name, and the channels that
    /// carry prose tell it in the kind's sentence.
    pub kind: &'static Kind,
    /// The values the kind's words are filled with.
    pub payload: Value,
}

/// A notice as it travels in an outbox event.
#[derive(Debug, Serialize, Deserialize)]
struct Told {
    kind: String,
    payload: Value,
    summary: String,
}

impl From<&Notice> for Told {
    fn from(notice: &Notice) -> Self {
        Self {
            kind: notice.kind.name.to_owned(),
            payload: notice.payload.clone(),
            summary: notice.kind.summary(&notice.payload),
        }
    }
}

/// Tell a user something once the transaction commits, and never if it rolls back. The
/// transaction is the calling area's own, and the notice is written into that area's outbox.
pub async fn notice(tx: &mut PgConnection, user: UserId, notice: &Notice) -> Result<()> {
    let told = Told::from(notice);
    Ok(riffle_service_outbox::publish(tx, NOTICE, Some(user), &told).await?)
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
            .routes(routes!(push_key))
            .with_state(self.clone())
    }

    /// Delete each notice read more than a year ago, with what carried it to other channels.
    /// A notice never read stays until its reader's account is erased.
    pub async fn sweep(&self) -> Result<()> {
        let mut tx = self.inner.db.begin().await?;
        sqlx::query!(
            "DELETE FROM deliveries WHERE event_id IN ( \
                 SELECT event_id FROM deliveries \
                 WHERE channel = 'in_app' AND read_at < now() - interval '1 year')"
        )
        .execute(&mut *tx)
        .await?;
        Ok(tx.commit().await?)
    }

    /// Tell a user something now, for work that has no transaction of its own to write a
    /// [`notice`] in. A channel that fails is written down as failed and stops nothing else.
    pub async fn notify(&self, user: UserId, notice: &Notice) -> Result<()> {
        self.deliver(Uuid::now_v7(), user, &Told::from(notice))
            .await
            .map(|_failed| ())
    }

    /// List a notice and carry it by each channel the user asked for that has not already
    /// carried this event, and say how many channels failed.
    async fn deliver(&self, event_id: Uuid, user: UserId, told: &Told) -> Result<usize> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let listed = sqlx::query_scalar!(
            "INSERT INTO deliveries (event_id, user_id, kind, payload, channel, state) \
             VALUES ($1, $2, $3, $4, 'in_app', 'delivered') \
             ON CONFLICT (event_id) WHERE channel = 'in_app' DO NOTHING RETURNING delivery_id",
            event_id,
            user.0,
            told.kind,
            told.payload
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(delivery) = listed {
            riffle_service_channel::publish(&mut tx, &topic(user), delivery).await?;
        }
        let waiting = sqlx::query!(
            "SELECT subscription_id, channel, endpoint, secret FROM subscriptions s \
             WHERE user_id = $1 AND kind IN ($2, '*') AND NOT EXISTS ( \
                 SELECT FROM deliveries d WHERE d.event_id = $3 \
                 AND d.subscription_id = s.subscription_id AND d.state = 'delivered')",
            user.0,
            told.kind,
            event_id
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut failed = 0;
        for subscription in waiting {
            let sent = self
                .carry(
                    user,
                    told,
                    &subscription.channel,
                    subscription.endpoint.as_deref(),
                    subscription.secret.as_deref(),
                )
                .await;
            let mut tx = self.inner.db.acting(user, user.into()).await?;
            if sent.as_ref().is_err_and(|problem| problem.code == GONE) {
                sqlx::query!(
                    "DELETE FROM subscriptions WHERE subscription_id = $1",
                    subscription.subscription_id
                )
                .execute(&mut *tx)
                .await?;
            } else {
                if let Err(problem) = &sent {
                    tracing::warn!(target: "riffle::notifications", code = problem.code, channel = subscription.channel);
                    failed += 1;
                }
                sqlx::query!(
                    "INSERT INTO deliveries (event_id, subscription_id, user_id, kind, payload, channel, state) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7) \
                     ON CONFLICT (event_id, subscription_id) WHERE subscription_id IS NOT NULL \
                     DO UPDATE SET state = EXCLUDED.state",
                    event_id,
                    subscription.subscription_id,
                    user.0,
                    told.kind,
                    told.payload,
                    subscription.channel,
                    if sent.is_ok() { "delivered" } else { "failed" }
                )
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
        }
        Ok(failed)
    }

    async fn carry(
        &self,
        user: UserId,
        told: &Told,
        channel: &str,
        endpoint: Option<&str>,
        webhook_secret: Option<&str>,
    ) -> Result<()> {
        let unavailable = || Problem::internal("a subscription outlived its carrier");
        match (channel, endpoint, webhook_secret) {
            // While no mail provider is configured, an email subscription carries nothing.
            ("email", ..) if !self.inner.mailer.sends() => Ok(()),
            ("email", ..) => {
                let Some(to) = self.inner.accounts.email(user).await? else {
                    return Ok(());
                };
                let message = Message {
                    to,
                    subject: "A notice from Riffle".to_owned(),
                    text: told.summary.clone(),
                };
                self.inner.mailer.send(message).await
            }
            ("push", Some(token), _) => {
                let outside = self.inner.outside.as_ref().ok_or_else(unavailable)?;
                outside.push(token, &told.kind, &told.summary).await
            }
            ("webhook", Some(address), Some(webhook_secret)) => {
                let outside = self.inner.outside.as_ref().ok_or_else(unavailable)?;
                let body =
                    serde_json::json!({ "kind": told.kind, "payload": told.payload }).to_string();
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

/// Lists and carries the notices other areas wrote into their outboxes. An event that a
/// channel did not carry fails, so the relay brings it back for that channel.
#[async_trait]
impl Consumer for Notifications {
    fn name(&self) -> &'static str {
        "notifications.delivery"
    }

    async fn consume(&self, event: &Relayed) -> Result<()> {
        if let (Some(told), Some(user)) = (told(event)?, event.user_id) {
            let failed = self.deliver(event.event_id, UserId(user), &told).await?;
            if failed > 0 {
                return Err(Problem::unavailable(
                    "notifications.channel_failed",
                    "A channel did not carry the notice.",
                )
                .with("channels", failed));
            }
        }
        Ok(())
    }
}

/// The notice an event tells, if it tells one: a notice an area wrote, or a change in the
/// accounts area its user is told of.
fn told(event: &Relayed) -> Result<Option<Told>> {
    if event.kind == NOTICE {
        return serde_json::from_value(event.payload.clone())
            .map(Some)
            .map_err(Problem::internal);
    }
    let taken = event.is(
        riffle_service_accounts::AREA,
        riffle_service_accounts::HANDLE_TAKEN,
    );
    Ok(taken.then(|| {
        Told::from(&Notice {
            kind: &kinds::HANDLE_TAKEN,
            payload: event.payload.clone(),
        })
    }))
}

/// One notice in the list a user reads.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NoticeView {
    /// The notice's place in the list, which marks it read and names it in the live stream.
    pub delivery_id: i64,
    /// What it is about, such as `trading.offered`. A client finds its words by this.
    pub kind: String,
    /// The values the kind's words are filled with.
    #[schema(value_type = Object)]
    pub payload: Value,
    /// When it was listed.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the user first marked it read, if they have.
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
    /// For push, the browser's Web Push subscription as the JSON text that
    /// `JSON.stringify(subscription)` gives; for a webhook, its HTTPS address. Not given for
    /// email. At most 1024 characters.
    pub endpoint: Option<String>,
}

/// A channel the user asked for.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SubscriptionView {
    /// The subscription, by which it is stopped.
    pub subscription_id: Uuid,
    /// The kind of notice, or `*` for every kind.
    pub kind: String,
    /// `email`, `push`, or `webhook`.
    pub channel: String,
    /// The push subscription in one standard form, or the webhook's address.
    pub endpoint: Option<String>,
    /// When it was asked for.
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
async fn stream(State(area): State<Notifications>, actor: Actor) -> Result<Response> {
    let deliveries = live::follow(area.inner.channel.as_ref(), AREA, &topic(actor.user))?;
    Ok(live::stream(deliveries.map(|delivery| {
        Event::default().event("notice").data(delivery.to_string())
    })))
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
    if body
        .endpoint
        .as_ref()
        .is_some_and(|endpoint| endpoint.is_empty() || endpoint.len() > ENDPOINT_MOST)
    {
        return Err(malformed("endpoint"));
    }
    let carried = area.inner.outside.is_some();
    let mailed = area.inner.mailer.sends();
    let (endpoint, webhook_secret) = match (body.channel.as_str(), body.endpoint.as_deref()) {
        ("email", None) if mailed => (None, None),
        ("email", None) => {
            return Err(Problem::invalid(
                "notifications.channel_unavailable",
                "This channel is not available yet.",
            ));
        }
        ("push", Some(token)) if carried => (Some(Subscription::read(token)?.text()), None),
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

/// The key a browser subscribes to push with.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PushKey {
    /// The service's public key, an uncompressed P-256 point in unpadded base64url: the
    /// `applicationServerKey` a browser subscribes with.
    pub key: String,
}

/// The key a browser subscribes to push with. It is made once, and every copy of the
/// service signs with it.
#[utoipa::path(
    get,
    path = "/push/key",
    tag = "notifications",
    responses((status = 200, body = PushKey))
)]
async fn push_key(State(area): State<Notifications>) -> Result<Json<PushKey>> {
    if area.inner.outside.is_none() {
        return Err(Problem::unavailable(
            "notifications.push_unavailable",
            "Push is not available.",
        ));
    }
    let key = push::key(&area.inner.db).await?;
    Ok(Json(PushKey {
        key: push::encoded(&key.public_key()),
    }))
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
