//! The token endpoint (RFC 6749, section 3.2) and the revocation endpoint (RFC 7009), which
//! an app calls itself, outside any browser. Both take a form and answer refusals in OAuth's
//! own shape.

use axum::extract::State;
use axum::extract::rejection::FormRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use riffle_service_kernel::request::Client;
use riffle_service_kernel::{UserId, db, secret};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::clients::Registered;
use super::{Refusal, no_store, s256, verifier_well_formed};
use crate::sessions::{Granted, Holder, NotRotated};
use crate::{Accounts, events};

/// A token request (RFC 6749, sections 4.1.3 and 6), sent as a form.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
pub struct TokenRequest {
    /// `authorization_code` or `refresh_token`.
    pub grant_type: Option<String>,
    /// For `authorization_code`: the code the user was sent back with.
    pub code: Option<String>,
    /// For `authorization_code`: the address, exactly as the request named it, if it did.
    pub redirect_uri: Option<String>,
    /// For `authorization_code`: the verifier whose S256 digest the request sent.
    pub code_verifier: Option<String>,
    /// For `refresh_token`: the refresh token the app was last given.
    pub refresh_token: Option<String>,
    /// For `refresh_token`: no more than the scopes already held. Tokens always carry all of
    /// them, and the answer says which.
    pub scope: Option<String>,
    /// The resource the tokens are for, which must be the grant's (RFC 8707).
    pub resource: Option<String>,
    /// A public client names itself here.
    pub client_id: Option<String>,
    /// A confidential client using `client_secret_post` sends its secret here.
    pub client_secret: Option<String>,
}

/// The tokens an app is given (RFC 6749, section 5.1).
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TokenResponse {
    /// What the app sends as `Authorization: Bearer`, for a few minutes.
    pub access_token: String,
    /// Always `Bearer`.
    pub token_type: String,
    /// Seconds until the access token stops working.
    pub expires_in: i64,
    /// What the app trades for the next pair. It works once.
    pub refresh_token: String,
    /// The scopes the access token carries, separated by spaces.
    pub scope: String,
}

/// A token to revoke (RFC 7009, section 2.1), sent as a form.
#[derive(Debug, Default, Deserialize, Serialize, ToSchema)]
pub struct Revocation {
    /// An access token or a refresh token the app was given.
    pub token: Option<String>,
    /// `access_token` or `refresh_token`. Either finds the session; the hint is not needed.
    pub token_type_hint: Option<String>,
    /// A public client names itself here.
    pub client_id: Option<String>,
    /// A confidential client using `client_secret_post` sends its secret here.
    pub client_secret: Option<String>,
}

fn malformed() -> Refusal {
    Refusal::bad(
        "invalid_request",
        "The body is not a form this endpoint takes.",
    )
}

fn grant_refused() -> Refusal {
    Refusal::bad(
        "invalid_grant",
        "The code or refresh token is unknown, used, ended, or not this client's.",
    )
}

/// Trade an authorization code, or a refresh token, for an access token and a refresh token.
#[utoipa::path(
    post,
    path = "/oauth/token",
    tag = "accounts",
    request_body(content = TokenRequest, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, body = TokenResponse),
        (status = 400, body = super::OAuthError, description = "The request is refused."),
        (status = 401, body = super::OAuthError, description = "The client did not prove which it is."),
    )
)]
pub(crate) async fn issue_token(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    client: Client,
    form: std::result::Result<Form<TokenRequest>, FormRejection>,
) -> std::result::Result<Response, Refusal> {
    let Ok(Form(asked)) = form else {
        return Err(malformed());
    };
    let caller = accounts
        .calling_client(
            &headers,
            asked.client_id.as_deref(),
            asked.client_secret.as_deref(),
        )
        .await?;
    let issued = match asked.grant_type.as_deref() {
        Some("authorization_code") => accounts.redeem(&caller, &asked, &client).await?,
        Some("refresh_token") => accounts.refresh(&caller, &asked).await?,
        Some(_) => {
            return Err(Refusal::bad(
                "unsupported_grant_type",
                "The grant types are authorization_code and refresh_token.",
            ));
        }
        None => return Err(Refusal::bad("invalid_request", "Name a grant_type.")),
    };
    Ok((StatusCode::OK, no_store(), Json(issued)).into_response())
}

impl Accounts {
    /// Trade an authorization code for tokens, once. A code presented again ends the
    /// session it was first traded for (RFC 6749, section 4.1.2).
    async fn redeem(
        &self,
        caller: &Registered,
        asked: &TokenRequest,
        client: &Client,
    ) -> std::result::Result<TokenResponse, Refusal> {
        let code = asked.code.as_deref().ok_or_else(grant_refused)?;
        let digest = secret::digest(code);
        let mut tx = self.inner.db.presenting(&digest).await?;
        let Some(user) = sqlx::query_scalar!(
            "SELECT user_id FROM authorization_codes WHERE code_sha256 = $1",
            digest
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(grant_refused());
        };
        let user = UserId(user);
        db::act(&mut tx, user, user.into()).await?;
        let found = sqlx::query!(
            r#"SELECT c.grant_id, c.scopes, c.redirect_uri, c.code_challenge, c.redeemed_at,
                      c.session_id, c.expires_at > now() AS "live!", g.client_id, g.resource,
                      g.revoked_at IS NULL AS "in_force!"
               FROM authorization_codes c JOIN grants g USING (grant_id)
               WHERE c.code_sha256 = $1 FOR UPDATE OF c"#,
            digest
        )
        .fetch_one(&mut *tx)
        .await?;
        if found.redeemed_at.is_some() {
            if let Some(session_id) = found.session_id {
                sqlx::query!("DELETE FROM sessions WHERE session_id = $1", session_id)
                    .execute(&mut *tx)
                    .await?;
            }
            let detail = serde_json::json!({ "grant_id": found.grant_id });
            events::record(&mut tx, user, "code_reused", None, detail).await?;
            tx.commit().await?;
            return Err(grant_refused());
        }
        let proved = asked.code_verifier.as_deref().is_some_and(|verifier| {
            verifier_well_formed(verifier) && s256(verifier) == found.code_challenge
        });
        let same_address = found.redirect_uri.is_none() || asked.redirect_uri == found.redirect_uri;
        let usable = found.live && found.in_force && found.client_id == caller.client_id;
        if !(usable && proved && same_address) {
            return Err(grant_refused());
        }
        if asked
            .resource
            .as_ref()
            .is_some_and(|resource| *resource != found.resource)
        {
            return Err(Refusal::bad(
                "invalid_target",
                "The resource is not the one the user agreed to.",
            ));
        }

        let grant = Granted {
            grant_id: found.grant_id,
            scopes: &found.scopes,
        };
        let opened = self
            .open(&mut tx, user, Holder::App, "grant", client, Some(grant))
            .await?;
        sqlx::query!(
            "UPDATE authorization_codes SET redeemed_at = now(), session_id = $2 WHERE code_sha256 = $1",
            digest,
            opened.session_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(self.issued(
            opened.access.expect("an app's session has an access token"),
            opened.secret,
            &found.scopes,
        ))
    }

    /// Trade a refresh token for the next pair.
    async fn refresh(
        &self,
        caller: &Registered,
        asked: &TokenRequest,
    ) -> std::result::Result<TokenResponse, Refusal> {
        let token = asked.refresh_token.as_deref().ok_or_else(grant_refused)?;
        let scopes: Vec<String> = asked
            .scope
            .as_deref()
            .unwrap_or_default()
            .split(' ')
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect();
        let rotated = self
            .rotate(token, Holder::App, Some(&caller.client_id), &scopes)
            .await?
            .map_err(|refused| match refused {
                NotRotated::Refused => grant_refused(),
                NotRotated::Scope => Refusal::bad(
                    "invalid_scope",
                    "A refresh asks for no more than the scopes already held.",
                ),
            })?;
        let carried = rotated.scopes.expect("an app's session carries its scopes");
        Ok(self.issued(rotated.access, rotated.refresh, &carried))
    }

    fn issued(&self, access: String, refresh: String, scopes: &[String]) -> TokenResponse {
        TokenResponse {
            access_token: access,
            token_type: "Bearer".to_owned(),
            expires_in: self.inner.settings.access_lifetime.whole_seconds(),
            refresh_token: refresh,
            scope: scopes.join(" "),
        }
    }
}

/// Revoke one of the app's tokens, which ends the session it belongs to: its refresh token
/// and its access token both stop working. A token that is unknown, ended, or another
/// client's is answered the same way, and changes nothing (RFC 7009, section 2.2).
#[utoipa::path(
    post,
    path = "/oauth/revocation",
    tag = "accounts",
    request_body(content = Revocation, content_type = "application/x-www-form-urlencoded"),
    responses(
        (status = 200, description = "The token no longer works, if it ever did."),
        (status = 401, body = super::OAuthError, description = "The client did not prove which it is."),
    )
)]
pub(crate) async fn revoke_app_token(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    form: std::result::Result<Form<Revocation>, FormRejection>,
) -> std::result::Result<Response, Refusal> {
    let Ok(Form(asked)) = form else {
        return Err(malformed());
    };
    let caller = accounts
        .calling_client(
            &headers,
            asked.client_id.as_deref(),
            asked.client_secret.as_deref(),
        )
        .await?;
    let token = asked.token.as_deref().ok_or_else(malformed)?;
    let digest = secret::digest(token);
    let mut tx = accounts.inner.db.presenting(&digest).await?;
    let found = sqlx::query!(
        "SELECT session_id, user_id, grant_id FROM sessions \
         WHERE kind = 'app' AND (secret_sha256 = $1 OR access_sha256 = $1)",
        digest
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(found) = found {
        let user = UserId(found.user_id);
        db::act(&mut tx, user, user.into()).await?;
        let ended = sqlx::query!(
            "DELETE FROM sessions s USING grants g \
             WHERE s.session_id = $1 AND g.grant_id = s.grant_id AND g.client_id = $2",
            found.session_id,
            caller.client_id
        )
        .execute(&mut *tx)
        .await?;
        if ended.rows_affected() > 0 {
            let detail = serde_json::json!({ "grant_id": found.grant_id });
            events::record(&mut tx, user, "app_token_revoked", None, detail).await?;
        }
        tx.commit().await?;
    }
    Ok((StatusCode::OK, no_store()).into_response())
}
