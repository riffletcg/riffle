//! The apps a user has let act for them, which they can read and revoke at any time.
//! Revoking a grant ends every session of the app's at once.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Client, InPath};
use riffle_service_kernel::{Actor, Problem, Result};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::consents::{SERVER_READABLE, take_back};
use crate::{Accounts, events};

/// An app the user let act for them.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GrantView {
    /// Also the id the app's uses are logged under in the access log.
    pub grant_id: Uuid,
    /// The app, by the id it registered under.
    pub client_id: String,
    /// The name the app gave itself, which nobody has checked.
    pub client_name: Option<String>,
    /// The home page the app gave, which nobody has checked.
    pub client_uri: Option<String>,
    /// Whether Riffle has checked the app.
    pub client_verified: bool,
    /// What the app's tokens are for.
    pub resource: String,
    /// Every scope the user has given the app.
    pub scopes: Vec<String>,
    /// When the user first agreed.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the app last used a token, as far as its sessions still say.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
    /// When the user revoked the grant, if they have.
    #[serde(with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
}

/// Every app the user has let act for them, and the ones they revoked.
#[utoipa::path(get, path = "/grants", tag = "accounts", responses((status = 200, body = [GrantView])))]
pub(crate) async fn list_grants(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<GrantView>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let grants = sqlx::query_as!(
        GrantView,
        r#"SELECT g.grant_id, g.client_id, c.name AS client_name, c.uri AS client_uri,
                  c.verified AS client_verified, g.resource,
                  g.scopes, g.created_at, g.revoked_at,
                  (SELECT max(s.last_seen_at) FROM sessions s WHERE s.grant_id = g.grant_id)
                      AS last_used_at
           FROM grants g JOIN clients c USING (client_id)
           WHERE g.user_id = $1 ORDER BY g.grant_id"#,
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(grants))
}

/// Revoke a grant. Every token the app holds under it stops working at once, and the grant
/// stays in the list. Each private set the grant made readable stops being readable, unless
/// another app's grant still reads it or the user agreed to it themselves.
#[utoipa::path(
    delete,
    path = "/grants/{grant_id}",
    tag = "accounts",
    params(("grant_id" = Uuid, Path, description = "The grant to revoke."), Key),
    responses((status = 204))
)]
pub(crate) async fn revoke_grant(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    InPath(grant_id): InPath<Uuid>,
) -> Result<Response> {
    let user = actor.user;
    let area = accounts.clone();
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let revoked = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                let scopes = sqlx::query_scalar!(
                    "UPDATE grants SET revoked_at = now() WHERE grant_id = $1 AND revoked_at IS NULL \
                     RETURNING scopes",
                    grant_id
                )
                .fetch_optional(&mut **tx)
                .await?
                .ok_or_else(Problem::not_found)?;
                sqlx::query!("DELETE FROM sessions WHERE grant_id = $1", grant_id)
                    .execute(&mut **tx)
                    .await?;
                let others = sqlx::query_scalar!(
                    "SELECT scopes FROM grants WHERE user_id = $1 AND revoked_at IS NULL",
                    user.0
                )
                .fetch_all(&mut **tx)
                .await?;
                let read_by = |scopes: &[String]| -> Vec<String> {
                    scopes.iter().flat_map(|scope| area.readable(scope)).collect()
                };
                let still_read = read_by(&others.concat());
                let alone: Vec<String> = read_by(&scopes)
                    .into_iter()
                    .filter(|set| !still_read.contains(set))
                    .map(|set| format!("{SERVER_READABLE}{set}"))
                    .collect();
                take_back(tx, user, &alone, true).await?;
                let detail = serde_json::json!({ "grant_id": grant_id });
                events::record(tx, user, "grant_revoked", Some(&client), detail).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(revoked)
}
