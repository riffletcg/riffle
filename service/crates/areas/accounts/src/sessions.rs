//! Sessions: how a request is recognised as a signed-in user's.
//!
//! A browser holds a cookie only its own host receives and no script can read. A device
//! holds a refresh token, and trades it for an access token that lives a few minutes. A tool
//! holds a token its user made for it. Each is random, and the service stores its digest.

use axum::Json;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::request::{Body, Client, InPath, cookie, text};
use riffle_service_kernel::{Actor, Problem, Result, TrustLevel, Tx, UserId, Via, db, secret};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Accounts, events};

/// The browser's session cookie. The prefix makes a browser refuse it unless it is set by
/// this host, over TLS, for every path.
pub const SESSION_COOKIE: &str = "__Host-riffle_session";
/// Left in the browser that asked for a sign-in link, so the link opens nowhere else.
pub const LINK_COOKIE: &str = "__Host-riffle_link";

const BROWSER_SECRET: &str = "rfs";
const REFRESH_TOKEN: &str = "rfr";
const ACCESS_TOKEN: &str = "rfa";
pub(crate) const PERSONAL_TOKEN: &str = "rfp";

/// What kind of client is signing in, which decides how it holds its session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    /// A browser, which is given a cookie.
    #[default]
    Browser,
    /// An app, which is given a refresh token and an access token.
    Device,
}

impl ClientKind {
    fn name(self) -> &'static str {
        match self {
            Self::Browser => "browser",
            Self::Device => "device",
        }
    }
}

/// A cookie as a response sets it.
pub(crate) fn set_cookie(name: &str, value: &str, lifetime: Duration) -> HeaderValue {
    let cookie = format!(
        "{name}={value}; Path=/; Max-Age={}; Secure; HttpOnly; SameSite=Lax",
        lifetime.whole_seconds()
    );
    HeaderValue::from_str(&cookie).expect("a cookie made of a name and a token is a header value")
}

/// A session that has just begun, with the secrets its client is about to be given.
pub(crate) struct SignedIn {
    kind: ClientKind,
    body: SessionStarted,
    secret: String,
    lifetime: Duration,
}

/// What a client is told when it has signed in.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionStarted {
    pub user_id: UserId,
    pub session_id: Uuid,
    /// For a device: what it trades for a new access token. A browser gets a cookie.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// For a device: what it sends as `Authorization: Bearer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
    /// Seconds until the access token stops working.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_expires_in: Option<i64>,
}

impl IntoResponse for SignedIn {
    fn into_response(mut self) -> Response {
        let mut headers = HeaderMap::new();
        // Whichever way the sign-in began, the link's binder has done its work.
        headers.append(
            header::SET_COOKIE,
            set_cookie(LINK_COOKIE, "", Duration::ZERO),
        );
        match self.kind {
            ClientKind::Browser => {
                headers.append(
                    header::SET_COOKIE,
                    set_cookie(SESSION_COOKIE, &self.secret, self.lifetime),
                );
            }
            ClientKind::Device => self.body.refresh_token = Some(self.secret),
        }
        (headers, Json(self.body)).into_response()
    }
}

impl Accounts {
    /// Begin a session for a user who has just proved who they are, ending the one the
    /// request came with, so that a session's secret never outlives a sign-in.
    pub(crate) async fn sign_in(
        &self,
        tx: &mut Tx,
        user: UserId,
        current: Option<&Actor>,
        kind: ClientKind,
        method: &str,
        client: &Client,
    ) -> Result<SignedIn> {
        if let Some(Actor {
            user: previous,
            via: Via::Session { session_id, .. },
            ..
        }) = current
        {
            db::act(tx, *previous, (*previous).into()).await?;
            sqlx::query!("DELETE FROM sessions WHERE session_id = $1", session_id)
                .execute(&mut **tx)
                .await?;
        }
        db::act(tx, user, user.into()).await?;

        let settings = &self.inner.settings;
        let session_id = Uuid::now_v7();
        let (secret, access) = match kind {
            ClientKind::Browser => (secret::generate(BROWSER_SECRET), None),
            ClientKind::Device => (
                secret::generate(REFRESH_TOKEN),
                Some(secret::generate(ACCESS_TOKEN)),
            ),
        };
        sqlx::query!(
            "INSERT INTO sessions (session_id, user_id, kind, secret_sha256, access_sha256, \
                 access_expires_at, method, user_agent, ip_prefix, idle_until, expires_at) \
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(secs => $6), $7, $8, $9, \
                 now() + make_interval(secs => $10), now() + make_interval(secs => $11))",
            session_id,
            user.0,
            kind.name(),
            secret::digest(&secret),
            access.as_deref().map(secret::digest),
            settings.access_lifetime.as_seconds_f64(),
            method,
            client.user_agent,
            client.prefix(),
            settings.session_idle.as_seconds_f64(),
            settings.session_lifetime.as_seconds_f64(),
        )
        .execute(&mut **tx)
        .await?;
        events::record(
            tx,
            user,
            "signed_in",
            Some(client),
            serde_json::json!({ "method": method }),
        )
        .await?;

        Ok(SignedIn {
            kind,
            secret,
            lifetime: settings.session_lifetime,
            body: SessionStarted {
                user_id: user,
                session_id,
                refresh_token: None,
                access_expires_in: access
                    .as_ref()
                    .map(|_| settings.access_lifetime.whole_seconds()),
                access_token: access,
            },
        })
    }

    /// Who a request acts for, by the cookie or the bearer token it carries. A request with
    /// neither acts for nobody; one with a bearer token nobody issued is refused, so that a
    /// tool with a dead token is told so and does not go on as a stranger.
    pub async fn resolve(&self, headers: &HeaderMap) -> Result<Option<Actor>> {
        let bearer = text(headers, header::AUTHORIZATION.as_str())
            .and_then(|value| value.strip_prefix("Bearer "));
        match bearer {
            Some(token) if token.starts_with(PERSONAL_TOKEN) => {
                self.by_token(token).await.and_then(known)
            }
            // The platform's token for the consented feed acts for nobody; the feed checks it.
            Some(token) if token.starts_with(riffle_service_consented::READER) => Ok(None),
            Some(token) => self.by_session(token, true).await.and_then(known),
            None => match cookie(headers, SESSION_COOKIE) {
                Some(secret) => self.by_session(secret, false).await,
                None => Ok(None),
            },
        }
    }

    async fn by_session(&self, secret: &str, access_token: bool) -> Result<Option<Actor>> {
        let digest = secret::digest(secret);
        let mut tx = self.inner.db.presenting(&digest).await?;
        let Some(session) = sqlx::query!(
            "SELECT session_id, user_id, method, authenticated_at FROM sessions \
             WHERE CASE WHEN $1 THEN access_sha256 = $2 AND access_expires_at > now() \
                        ELSE kind = 'browser' AND secret_sha256 = $2 END \
               AND least(expires_at, idle_until) > now()",
            access_token,
            digest
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };
        let via = Via::Session {
            session_id: session.session_id,
            passkey: session.method == "passkey",
        };
        let actor = actor(
            &mut tx,
            UserId(session.user_id),
            via,
            session.authenticated_at,
        )
        .await?;
        // A session in use is written to once a minute at most, not on every request.
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = now(), idle_until = now() + make_interval(secs => $2) \
             WHERE session_id = $1 AND last_seen_at < now() - interval '1 minute'",
            session.session_id,
            self.inner.settings.session_idle.as_seconds_f64()
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(actor)
    }

    async fn by_token(&self, token: &str) -> Result<Option<Actor>> {
        let digest = secret::digest(token);
        let mut tx = self.inner.db.presenting(&digest).await?;
        let Some(found) = sqlx::query!(
            "SELECT token_id, user_id, scopes FROM tokens \
             WHERE token_sha256 = $1 AND revoked_at IS NULL AND expires_at > now()",
            digest
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };
        let via = Via::Token {
            token_id: found.token_id,
            scopes: found.scopes,
        };
        let actor = actor(
            &mut tx,
            UserId(found.user_id),
            via,
            OffsetDateTime::now_utc(),
        )
        .await?;
        sqlx::query!(
            "UPDATE tokens SET last_used_at = now() WHERE token_id = $1 \
             AND coalesce(last_used_at, '-infinity') < now() - interval '1 minute'",
            found.token_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(actor)
    }
}

fn known(actor: Option<Actor>) -> Result<Option<Actor>> {
    match actor {
        Some(actor) => Ok(Some(actor)),
        None => Err(Problem::new(
            StatusCode::UNAUTHORIZED,
            "request.credential_invalid",
            "This token is not one the service issued, or it has ended.",
        )),
    }
}

/// The actor a credential stands for, read as that user. An erased account has none.
async fn actor(
    tx: &mut Tx,
    user: UserId,
    via: Via,
    authenticated_at: OffsetDateTime,
) -> Result<Option<Actor>> {
    db::act(tx, user, user.into()).await?;
    let row = sqlx::query!(
        "SELECT trust_level, staff FROM users WHERE user_id = $1 AND deleted_at IS NULL",
        user.0
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|row| Actor {
        user,
        space: user.into(),
        trust: TrustLevel(row.trust_level),
        staff: row.staff,
        via,
        authenticated_at,
    }))
}

/// Recognise who each request acts for, before any route sees it.
pub async fn authenticate(
    State(accounts): State<Accounts>,
    mut request: Request,
    next: Next,
) -> Response {
    match accounts.resolve(request.headers()).await {
        Ok(Some(actor)) => {
            let user = actor.user;
            request.extensions_mut().insert(actor);
            let mut response = next.run(request).await;
            // For the request log, which names the user and nothing else about them.
            response.extensions_mut().insert(user);
            response
        }
        Ok(None) => next.run(request).await,
        Err(problem) => problem.into_response(),
    }
}

/// Hold a token to the scopes it was made with, and write down each use of it where its
/// user can read it. An area's routes need `<area>:read` to read and `<area>:write` to
/// change something.
pub async fn token_scope(
    State((accounts, area)): State<(Accounts, &'static str)>,
    request: Request,
    next: Next,
) -> Response {
    let Some(actor) = request.extensions().get::<Actor>() else {
        return next.run(request).await;
    };
    let Via::Token { token_id, .. } = &actor.via else {
        return next.run(request).await;
    };
    let reads = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let scope = format!("{area}:{}", if reads { "read" } else { "write" });
    if !actor.allows(&scope) {
        return Problem::new(
            StatusCode::FORBIDDEN,
            "request.scope_required",
            "This token was not made for this.",
        )
        .with("scope", scope)
        .into_response();
    }
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str);
    let action = format!("{} {route}", request.method());
    match accounts
        .record_access(actor.user, "token", *token_id, &action)
        .await
    {
        Ok(()) => next.run(request).await,
        Err(problem) => problem.into_response(),
    }
}

/// Keep tokens out of the accounts area: what a user does to their own account, they do in
/// a session.
pub(crate) async fn sessions_only(request: Request, next: Next) -> Response {
    match request.extensions().get::<Actor>() {
        Some(Actor {
            via: Via::Token { .. },
            ..
        }) => Problem::new(
            StatusCode::FORBIDDEN,
            "request.session_required",
            "A token cannot do this. Sign in to do it.",
        )
        .into_response(),
        _ => next.run(request).await,
    }
}

/// One of a user's sessions, as they see it in a list.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionView {
    pub session_id: Uuid,
    pub kind: String,
    pub method: String,
    pub user_agent: String,
    pub ip_prefix: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub authenticated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_seen_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// Whether this is the session the request was made in.
    pub current: bool,
}

fn session_of(actor: &Actor) -> Result<Uuid> {
    match actor.via {
        Via::Session { session_id, .. } => Ok(session_id),
        Via::Token { .. } => Err(Problem::forbidden()),
    }
}

async fn sessions(tx: &mut Tx, actor: &Actor) -> Result<Vec<SessionView>> {
    let current = session_of(actor)?;
    Ok(sqlx::query_as!(
        SessionView,
        r#"SELECT session_id, kind, method, user_agent, ip_prefix, created_at, authenticated_at,
                  last_seen_at, expires_at, session_id = $2 AS "current!"
           FROM sessions WHERE user_id = $1 AND least(expires_at, idle_until) > now()
           ORDER BY session_id"#,
        actor.user.0,
        current
    )
    .fetch_all(&mut **tx)
    .await?)
}

/// The session this request was made in.
#[utoipa::path(get, path = "/session", tag = "accounts", responses((status = 200, body = SessionView)))]
pub(crate) async fn current_session(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<SessionView>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let found = sessions(&mut tx, &actor)
        .await?
        .into_iter()
        .find(|session| session.current);
    found.map(Json).ok_or_else(Problem::unauthenticated)
}

/// Sign out: end the session this request was made in.
#[utoipa::path(delete, path = "/session", tag = "accounts", responses((status = 204)))]
pub(crate) async fn sign_out(
    State(accounts): State<Accounts>,
    actor: Actor,
    client: Client,
) -> Result<Response> {
    accounts
        .end(&actor, session_of(&actor)?, "signed_out", &client)
        .await?;
    let cleared = [(
        header::SET_COOKIE,
        set_cookie(SESSION_COOKIE, "", Duration::ZERO),
    )];
    Ok((StatusCode::NO_CONTENT, cleared).into_response())
}

/// Every session the user is signed in with.
#[utoipa::path(get, path = "/sessions", tag = "accounts", responses((status = 200, body = [SessionView])))]
pub(crate) async fn list_sessions(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<SessionView>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    Ok(Json(sessions(&mut tx, &actor).await?))
}

/// End one of the user's sessions, on this device or another.
#[utoipa::path(
    delete,
    path = "/sessions/{session_id}",
    tag = "accounts",
    params(("session_id" = Uuid, Path, description = "The session to end.")),
    responses((status = 204))
)]
pub(crate) async fn end_session(
    State(accounts): State<Accounts>,
    actor: Actor,
    client: Client,
    InPath(session_id): InPath<Uuid>,
) -> Result<StatusCode> {
    accounts
        .end(&actor, session_id, "session_ended", &client)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

impl Accounts {
    async fn end(
        &self,
        actor: &Actor,
        session_id: Uuid,
        event: &str,
        client: &Client,
    ) -> Result<()> {
        let mut tx = self.inner.db.acting_as(actor).await?;
        let ended = sqlx::query!("DELETE FROM sessions WHERE session_id = $1", session_id)
            .execute(&mut *tx)
            .await?;
        if ended.rows_affected() == 0 {
            return Err(Problem::not_found());
        }
        events::record(
            &mut tx,
            actor.user,
            event,
            Some(client),
            serde_json::json!({ "session_id": session_id }),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// What a device sends for a new access token.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Refresh {
    pub refresh_token: String,
}

/// Trade a device's refresh token for a new access token and a new refresh token. The old
/// refresh token stops working.
#[utoipa::path(
    post,
    path = "/sessions/refresh",
    tag = "accounts",
    request_body = Refresh,
    responses((status = 200, body = SessionStarted))
)]
pub(crate) async fn refresh_session(
    State(accounts): State<Accounts>,
    Body(body): Body<Refresh>,
) -> Result<Json<SessionStarted>> {
    let settings = &accounts.inner.settings;
    let digest = secret::digest(&body.refresh_token);
    let mut tx = accounts.inner.db.presenting(&digest).await?;
    let refused = || {
        Problem::new(
            StatusCode::UNAUTHORIZED,
            "accounts.refresh_refused",
            "Sign in again.",
        )
    };
    let session = sqlx::query!(
        "SELECT session_id, user_id FROM sessions \
         WHERE kind = 'device' AND secret_sha256 = $1 AND least(expires_at, idle_until) > now()",
        digest
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(refused)?;
    let user = UserId(session.user_id);
    db::act(&mut tx, user, user.into()).await?;

    let (refresh, access) = (
        secret::generate(REFRESH_TOKEN),
        secret::generate(ACCESS_TOKEN),
    );
    sqlx::query!(
        "UPDATE sessions SET secret_sha256 = $2, access_sha256 = $3, \
             access_expires_at = now() + make_interval(secs => $4), last_seen_at = now(), \
             idle_until = now() + make_interval(secs => $5) \
         WHERE session_id = $1",
        session.session_id,
        secret::digest(&refresh),
        secret::digest(&access),
        settings.access_lifetime.as_seconds_f64(),
        settings.session_idle.as_seconds_f64(),
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(SessionStarted {
        user_id: user,
        session_id: session.session_id,
        refresh_token: Some(refresh),
        access_token: Some(access),
        access_expires_in: Some(settings.access_lifetime.whole_seconds()),
    }))
}
