//! Tokens a user makes for their own tools.
//!
//! A token carries the scopes it was made with and nothing more, ends on a date, is shown
//! once, and is stored as its digest. Every use of one is written to the access log.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::areas::AREAS;
use riffle_service_kernel::request::{Body, Client, InPath};
use riffle_service_kernel::{Actor, Problem, Result, secret};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::sessions::PERSONAL_TOKEN;
use crate::{AREA, Accounts, events, shape};

/// A token to make.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewToken {
    /// What the user calls the token, such as the tool it is for.
    pub name: String,
    /// What the token may do: `<area>:read` or `<area>:write`, for any area but accounts.
    pub scopes: Vec<String>,
    /// Days until the token ends. The default is 90, and the most is a year.
    pub expires_in_days: Option<u16>,
}

/// A token, without its secret.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TokenView {
    /// The token, as revoking it and the access log name it.
    pub token_id: Uuid,
    /// What the user calls the token.
    pub name: String,
    /// What the token may do.
    pub scopes: Vec<String>,
    /// When the token was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the token stops working.
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// When the token was last used, to the minute.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
    /// When the user revoked the token, if they have.
    #[serde(with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
}

/// A token that has just been made. This is the only time its secret is shown.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreatedToken {
    /// The token, as the list shows it.
    #[serde(flatten)]
    pub token: TokenView,
    /// What the tool sends as `Authorization: Bearer`.
    pub secret: String,
}

/// Every scope a token or an outside app's grant can hold: `<area>:read` and `<area>:write`
/// for every area but accounts, which only a session reaches.
pub(crate) fn scopes() -> impl Iterator<Item = String> {
    AREAS
        .iter()
        .filter(|area| area.name != AREA)
        .flat_map(|area| ["read", "write"].map(|right| format!("{}:{right}", area.name)))
}

/// Whether a scope is one a token can hold.
pub(crate) fn is_scope(scope: &str) -> bool {
    scopes().any(|known| known == scope)
}

/// The user's tokens.
#[utoipa::path(get, path = "/tokens", tag = "accounts", responses((status = 200, body = [TokenView])))]
pub(crate) async fn list_tokens(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<TokenView>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let tokens = sqlx::query_as!(
        TokenView,
        "SELECT token_id, name, scopes, created_at, expires_at, last_used_at, revoked_at \
         FROM tokens WHERE user_id = $1 ORDER BY token_id",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(tokens))
}

/// Make a token.
#[utoipa::path(
    post,
    path = "/tokens",
    tag = "accounts",
    request_body = NewToken,
    responses((status = 201, body = CreatedToken))
)]
pub(crate) async fn create_token(
    State(accounts): State<Accounts>,
    actor: Actor,
    client: Client,
    Body(body): Body<NewToken>,
) -> Result<Response> {
    accounts.fresh(&actor)?;
    let name = shape::label("name", &body.name)?;
    let longest = accounts.inner.settings.token_lifetime_most.whole_days();
    let days = body.expires_in_days.unwrap_or(90);
    if body.scopes.is_empty() || !body.scopes.iter().all(|scope| is_scope(scope)) {
        return Err(Problem::field_malformed("scopes"));
    }
    if !(1..=longest).contains(&i64::from(days)) {
        return Err(Problem::field_malformed("expires_in_days").with("most", longest));
    }

    let secret = secret::generate(PERSONAL_TOKEN);
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let token = sqlx::query_as!(
        TokenView,
        "INSERT INTO tokens (token_id, user_id, name, token_sha256, scopes, expires_at) \
         VALUES ($1, $2, $3, $4, $5, now() + make_interval(days => $6)) \
         RETURNING token_id, name, scopes, created_at, expires_at, last_used_at, revoked_at",
        Uuid::now_v7(),
        actor.user.0,
        name,
        secret::digest(&secret),
        &body.scopes,
        i32::from(days)
    )
    .fetch_one(&mut *tx)
    .await?;
    let detail = serde_json::json!({ "token_id": token.token_id, "scopes": token.scopes });
    events::record(&mut tx, actor.user, "token_created", Some(&client), detail).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(CreatedToken { token, secret })).into_response())
}

/// Revoke a token. It stops working at once and stays in the list.
#[utoipa::path(
    delete,
    path = "/tokens/{token_id}",
    tag = "accounts",
    params(("token_id" = Uuid, Path, description = "The token to revoke."), Key),
    responses((status = 204))
)]
pub(crate) async fn revoke_token(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    InPath(token_id): InPath<Uuid>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let revoked = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                let revoked = sqlx::query!(
                "UPDATE tokens SET revoked_at = now() WHERE token_id = $1 AND revoked_at IS NULL",
                token_id
            )
            .execute(&mut **tx)
            .await?;
                if revoked.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                let detail = serde_json::json!({ "token_id": token_id });
                events::record(tx, user, "token_revoked", Some(&client), detail).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(revoked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_names_an_area_other_than_accounts_and_a_right() {
        for scope in ["social:read", "catalog:read", "lists:write"] {
            assert!(is_scope(scope), "{scope}");
        }
        for scope in [
            "accounts:read",
            "social",
            "social:admin",
            "nowhere:read",
            ":read",
        ] {
            assert!(!is_scope(scope), "{scope}");
        }
    }
}
