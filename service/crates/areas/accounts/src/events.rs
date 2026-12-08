//! The two logs a user can read about their own account: what happened to how they sign in,
//! and every time a token or a member of staff reached their data.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Client, InQuery};
use riffle_service_kernel::{Actor, Result, Tx, UserId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Accounts;

/// Write down something that happened to how a user signs in. The transaction acts for them.
pub(crate) async fn record(
    tx: &mut Tx,
    user: UserId,
    kind: &str,
    client: Option<&Client>,
    detail: Value,
) -> Result<()> {
    sqlx::query!(
        "INSERT INTO security_events (user_id, kind, ip_prefix, detail) VALUES ($1, $2, $3, $4)",
        user.0,
        kind,
        client.and_then(Client::prefix),
        detail
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Accounts {
    /// Write down that a token, an app, a member of staff, or a judge reached a user's data.
    pub(crate) async fn record_access(
        &self,
        user: UserId,
        actor: &str,
        actor_id: Uuid,
        action: &str,
    ) -> Result<()> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        sqlx::query!(
            "INSERT INTO access_log (user_id, actor, actor_id, action) VALUES ($1, $2, $3, $4)",
            user.0,
            actor,
            actor_id,
            action
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Something that happened to how a user signs in.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SecurityEvent {
    /// The event's place in the log, which pages are read by.
    pub event_id: i64,
    /// What happened, such as `signed_in`, `passkey_added`, or `token_created`.
    pub kind: String,
    /// When it happened.
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    /// The network it happened from, with the address's last part removed.
    pub ip_prefix: Option<String>,
    /// What else the kind of event records, such as a session's or a grant's id.
    #[schema(value_type = Object)]
    pub detail: Value,
}

/// One time a token or a member of staff reached the user's data.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AccessEntry {
    /// The entry's place in the log, which pages are read by.
    pub entry_id: i64,
    /// `token` or `staff`.
    pub actor: String,
    /// The token, the grant, or the member of staff.
    pub actor_id: Uuid,
    /// The method and route reached, such as `GET /v1/lists/public`.
    pub action: String,
    /// When it was reached.
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

/// The user's security events, newest first.
#[utoipa::path(
    get,
    path = "/security-events",
    tag = "accounts",
    params(PageRequest),
    responses((status = 200, body = Page<SecurityEvent>))
)]
pub(crate) async fn list_security_events(
    State(accounts): State<Accounts>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<SecurityEvent>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let rows = sqlx::query_as!(
        SecurityEvent,
        "SELECT event_id, kind, at, ip_prefix, detail FROM security_events \
         WHERE user_id = $1 AND ($2::bigint IS NULL OR event_id < $2) \
         ORDER BY event_id DESC LIMIT $3",
        actor.user.0,
        page.after::<i64>()?,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(rows, page.size(), |event| event.event_id)))
}

/// Every time a token or a member of staff reached the user's data, newest first.
#[utoipa::path(
    get,
    path = "/access-log",
    tag = "accounts",
    params(PageRequest),
    responses((status = 200, body = Page<AccessEntry>))
)]
pub(crate) async fn list_access_log(
    State(accounts): State<Accounts>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<AccessEntry>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let rows = sqlx::query_as!(
        AccessEntry,
        "SELECT entry_id, actor, actor_id, action, at FROM access_log \
         WHERE user_id = $1 AND ($2::bigint IS NULL OR entry_id < $2) \
         ORDER BY entry_id DESC LIMIT $3",
        actor.user.0,
        page.after::<i64>()?,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(rows, page.size(), |entry| entry.entry_id)))
}
