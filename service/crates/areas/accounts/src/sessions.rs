//! Sessions: how a request is recognised as a signed-in user's.
//!
//! A browser holds a cookie only its own host receives and no script can read. A device
//! holds a refresh token, and trades it for an access token that lives a few minutes. An
//! outside app holds the same pair under a grant its user gave it. A tool holds a token its
//! user made for it. Each is random, and the service stores its digest.

use axum::Json;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use riffle_service_idempotency::{Key, once};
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
const APP_REFRESH_TOKEN: &str = "rfgr";
const APP_ACCESS_TOKEN: &str = "rfga";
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

/// What holds a session: a browser, one of Riffle's own apps, or an outside app under a
/// grant its user gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Holder {
    Browser,
    Device,
    App,
}

impl Holder {
    fn name(self) -> &'static str {
        match self {
            Self::Browser => "browser",
            Self::Device => "device",
            Self::App => "app",
        }
    }

    /// A new secret for the holder to keep, and, unless it keeps a cookie, a new access
    /// token.
    fn secrets(self) -> (String, Option<String>) {
        let (kept, access) = match self {
            Self::Browser => (BROWSER_SECRET, None),
            Self::Device => (REFRESH_TOKEN, Some(ACCESS_TOKEN)),
            Self::App => (APP_REFRESH_TOKEN, Some(APP_ACCESS_TOKEN)),
        };
        (secret::generate(kept), access.map(secret::generate))
    }
}

impl From<ClientKind> for Holder {
    fn from(kind: ClientKind) -> Self {
        match kind {
            ClientKind::Browser => Self::Browser,
            ClientKind::Device => Self::Device,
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
    /// The account signed in to.
    pub user_id: UserId,
    /// The session begun, as the user's list of sessions names it.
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

/// A session as it is stored, with the secrets its holder is about to be given.
pub(crate) struct Opened {
    pub session_id: Uuid,
    /// The cookie's value, or the refresh token.
    pub secret: String,
    pub access: Option<String>,
}

/// A refresh token traded for a new pair.
pub(crate) struct Rotated {
    pub user: UserId,
    pub session_id: Uuid,
    pub refresh: String,
    pub access: String,
    /// An app's scopes; nothing for a device, which may do all its user may.
    pub scopes: Option<Vec<String>>,
}

/// Why a refresh token was not traded.
#[derive(Debug, PartialEq)]
pub(crate) enum NotRotated {
    /// The token is unknown, ended, held by someone else, or was traded away before, in
    /// which case its session has now ended.
    Refused,
    /// The app asked for a scope the session does not carry.
    Scope,
}

/// An outside app's grant, which a session of the kind `app` belongs to.
pub(crate) struct Granted<'a> {
    pub grant_id: Uuid,
    pub scopes: &'a [String],
}

impl Accounts {
    /// Store a new session for a user, in a transaction that acts for them.
    pub(crate) async fn open(
        &self,
        tx: &mut Tx,
        user: UserId,
        holder: Holder,
        method: &str,
        client: &Client,
        grant: Option<Granted<'_>>,
    ) -> Result<Opened> {
        let settings = &self.inner.settings;
        let session_id = Uuid::now_v7();
        let (secret, access) = holder.secrets();
        sqlx::query!(
            "INSERT INTO sessions (session_id, user_id, kind, secret_sha256, access_sha256, \
                 access_expires_at, method, user_agent, ip_prefix, idle_until, expires_at, \
                 grant_id, scopes) \
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(secs => $6), $7, $8, $9, \
                 now() + make_interval(secs => $10), now() + make_interval(secs => $11), $12, $13)",
            session_id,
            user.0,
            holder.name(),
            secret::digest(&secret),
            access.as_deref().map(secret::digest),
            settings.access_lifetime.as_seconds_f64(),
            method,
            client.user_agent,
            client.prefix(),
            settings.session_idle.as_seconds_f64(),
            settings.session_lifetime.as_seconds_f64(),
            grant.as_ref().map(|grant| grant.grant_id),
            grant.as_ref().map(|grant| grant.scopes),
        )
        .execute(&mut **tx)
        .await?;
        Ok(Opened {
            session_id,
            secret,
            access,
        })
    }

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
        let opened = self
            .open(tx, user, kind.into(), method, client, None)
            .await?;
        events::record(
            tx,
            user,
            "signed_in",
            Some(client),
            serde_json::json!({ "method": method }),
        )
        .await?;

        let settings = &self.inner.settings;
        Ok(SignedIn {
            kind,
            secret: opened.secret,
            lifetime: settings.session_lifetime,
            body: SessionStarted {
                user_id: user,
                session_id: opened.session_id,
                refresh_token: None,
                access_expires_in: opened
                    .access
                    .as_ref()
                    .map(|_| settings.access_lifetime.whole_seconds()),
                access_token: opened.access,
            },
        })
    }

    /// Trade a refresh token for a new refresh token and a new access token, after which
    /// neither old one works.
    ///
    /// The session is locked while it is traded, so two requests with one token cannot both
    /// succeed. A token that was already traded away is reuse: either its holder or someone
    /// who copied it is still sending it, and nobody can tell which, so the session ends
    /// (RFC 9700, section 4.14.2). An app's token is traded only for the app it was issued
    /// to, and only for no more than the scopes it carries.
    pub(crate) async fn rotate(
        &self,
        refresh_token: &str,
        holder: Holder,
        client_id: Option<&str>,
        asked: &[String],
    ) -> Result<std::result::Result<Rotated, NotRotated>> {
        let settings = &self.inner.settings;
        let digest = secret::digest(refresh_token);
        let mut tx = self.inner.db.presenting(&digest).await?;
        let Some(found) = sqlx::query!(
            r#"SELECT session_id AS "session_id!", user_id AS "user_id!" FROM sessions
               WHERE secret_sha256 = $1 AND kind <> 'browser'
               UNION ALL
               SELECT session_id, user_id FROM retired_refresh_tokens WHERE secret_sha256 = $1"#,
            digest
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(Err(NotRotated::Refused));
        };
        let user = UserId(found.user_id);
        db::act(&mut tx, user, user.into()).await?;
        let Some(session) = sqlx::query!(
            r#"SELECT s.kind, s.secret_sha256 = $2 AS "current!",
                      least(s.expires_at, s.idle_until) > now() AS "live!",
                      s.scopes, g.client_id AS "client_id?"
               FROM sessions s LEFT JOIN grants g USING (grant_id)
               WHERE s.session_id = $1 FOR UPDATE OF s"#,
            found.session_id,
            digest
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(Err(NotRotated::Refused));
        };
        if session.kind != holder.name() || session.client_id.as_deref() != client_id {
            return Ok(Err(NotRotated::Refused));
        }
        if !session.current {
            sqlx::query!(
                "DELETE FROM sessions WHERE session_id = $1",
                found.session_id
            )
            .execute(&mut *tx)
            .await?;
            let detail = serde_json::json!({ "session_id": found.session_id });
            events::record(&mut tx, user, "refresh_reused", None, detail).await?;
            tx.commit().await?;
            return Ok(Err(NotRotated::Refused));
        }
        if !session.live {
            return Ok(Err(NotRotated::Refused));
        }
        let carried = session.scopes.as_deref().unwrap_or_default();
        if session.scopes.is_some() && !asked.iter().all(|scope| carried.contains(scope)) {
            return Ok(Err(NotRotated::Scope));
        }

        let (refresh, access) = holder.secrets();
        let access = access.expect("a holder that refreshes has an access token");
        sqlx::query!(
            "INSERT INTO retired_refresh_tokens (secret_sha256, session_id, user_id) VALUES ($1, $2, $3)",
            digest,
            found.session_id,
            user.0
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE sessions SET secret_sha256 = $2, access_sha256 = $3, \
                 access_expires_at = now() + make_interval(secs => $4), last_seen_at = now(), \
                 idle_until = now() + make_interval(secs => $5) \
             WHERE session_id = $1",
            found.session_id,
            secret::digest(&refresh),
            secret::digest(&access),
            settings.access_lifetime.as_seconds_f64(),
            settings.session_idle.as_seconds_f64(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(Rotated {
            user,
            session_id: found.session_id,
            refresh,
            access,
            scopes: session.scopes,
        }))
    }

    /// Who a request to a path acts for, by the cookie or the bearer token it carries, and
    /// whether it acts through an outside app. A request with neither acts for nobody; one
    /// with a bearer token nobody issued, or one issued for another resource, is refused, so
    /// that a tool with a dead token is told so and does not go on as a stranger.
    async fn resolve(&self, headers: &HeaderMap, path: &str) -> Result<Option<Recognised>> {
        let bearer = text(headers, header::AUTHORIZATION.as_str())
            .and_then(|value| value.strip_prefix("Bearer "));
        match bearer {
            Some(token) if token.starts_with(PERSONAL_TOKEN) => {
                self.by_token(token).await.and_then(known)
            }
            // The platform's token for the consented feed acts for nobody; the feed checks it.
            Some(token) if token.starts_with(riffle_service_consented::READER) => Ok(None),
            Some(token) => self.by_session(token, Some(path)).await.and_then(known),
            None => match cookie(headers, SESSION_COOKIE) {
                Some(secret) => self.by_session(secret, None).await,
                None => Ok(None),
            },
        }
    }

    /// The session a cookie, or an access token sent to a path, belongs to.
    async fn by_session(&self, secret: &str, sent_to: Option<&str>) -> Result<Option<Recognised>> {
        let digest = secret::digest(secret);
        let mut tx = self.inner.db.presenting(&digest).await?;
        let Some(session) = sqlx::query!(
            "SELECT session_id, user_id, method, authenticated_at, grant_id, scopes FROM sessions \
             WHERE CASE WHEN $1 THEN access_sha256 = $2 AND access_expires_at > now() \
                        ELSE kind = 'browser' AND secret_sha256 = $2 END \
               AND least(expires_at, idle_until) > now()",
            sent_to.is_some(),
            digest
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };
        let user = UserId(session.user_id);
        let via = match (session.grant_id, session.scopes) {
            (Some(grant_id), Some(scopes)) => Via::Token {
                token_id: grant_id,
                scopes,
            },
            _ => Via::Session {
                session_id: session.session_id,
                passkey: session.method == "passkey",
            },
        };
        let app = matches!(via, Via::Token { .. });
        let Some(recognised) = actor(&mut tx, user, via, session.authenticated_at, app).await?
        else {
            return Ok(None);
        };
        if let Some(grant_id) = session.grant_id {
            let resource = sqlx::query_scalar!(
                "SELECT resource FROM grants WHERE grant_id = $1 AND revoked_at IS NULL",
                grant_id
            )
            .fetch_optional(&mut *tx)
            .await?;
            let wanted = sent_to.and_then(|path| self.resource_at(path));
            if resource.is_none() || resource != wanted {
                return Ok(None);
            }
        }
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
        Ok(Some(recognised))
    }

    async fn by_token(&self, token: &str) -> Result<Option<Recognised>> {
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
        let recognised = actor(
            &mut tx,
            UserId(found.user_id),
            via,
            OffsetDateTime::now_utc(),
            false,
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
        Ok(recognised)
    }
}

/// Who a request acts for, whether through an outside app's grant, and whether staff closed
/// the account.
struct Recognised {
    actor: Actor,
    app: bool,
    closed: bool,
}

/// What the owner of a closed account may still do, in a session: read the account and why
/// it was closed, export it, erase it, and sign out.
const WHILE_CLOSED: &[(Method, &str)] = &[
    (Method::GET, "/v1/accounts/me"),
    (Method::POST, "/v1/accounts/export"),
    (Method::POST, "/v1/accounts/erasure"),
    (Method::GET, "/v1/accounts/session"),
    (Method::DELETE, "/v1/accounts/session"),
];

/// Left on a request made with an outside app's token, so that its use is logged as the
/// app's and not as a personal token's.
#[derive(Clone, Copy, Debug)]
pub struct ThroughApp;

fn known(recognised: Option<Recognised>) -> Result<Option<Recognised>> {
    match recognised {
        Some(recognised) => Ok(Some(recognised)),
        None => Err(Problem::new(
            StatusCode::UNAUTHORIZED,
            "request.credential_invalid",
            "This token is not one the service issued, or it has ended.",
        )),
    }
}

/// The actor a credential stands for, read as that user, and whether staff closed the
/// account. An erased account has none, and neither has a token of a closed one: only its
/// owner, in a session, may still reach it.
async fn actor(
    tx: &mut Tx,
    user: UserId,
    via: Via,
    authenticated_at: OffsetDateTime,
    app: bool,
) -> Result<Option<Recognised>> {
    db::act(tx, user, user.into()).await?;
    let row = sqlx::query!(
        r#"SELECT trust_level, staff, closed_at IS NOT NULL AS "closed!" FROM users
           WHERE user_id = $1 AND deleted_at IS NULL"#,
        user.0
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row
        .filter(|row| !row.closed || matches!(via, Via::Session { .. }))
        .map(|row| Recognised {
            actor: Actor {
                user,
                space: user.into(),
                trust: TrustLevel(row.trust_level),
                staff: row.staff,
                via,
                authenticated_at,
            },
            app,
            closed: row.closed,
        }))
}

/// Recognise who each request acts for, before any route sees it.
pub async fn authenticate(
    State(accounts): State<Accounts>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_owned();
    match accounts.resolve(request.headers(), &path).await {
        Ok(Some(Recognised { closed: true, .. }))
            if !WHILE_CLOSED.contains(&(request.method().clone(), path.as_str())) =>
        {
            Problem::new(
                StatusCode::FORBIDDEN,
                "accounts.closed",
                "Riffle closed this account. You can still read why and export your data.",
            )
            .into_response()
        }
        Ok(Some(Recognised { actor, app, .. })) => {
            let user = actor.user;
            request.extensions_mut().insert(actor);
            if app {
                request.extensions_mut().insert(ThroughApp);
            }
            let mut response = next.run(request).await;
            // For the request log, which names the user and nothing else about them.
            response.extensions_mut().insert(user);
            response
        }
        Ok(None) => next.run(request).await,
        Err(problem) if problem.status() == StatusCode::UNAUTHORIZED => {
            let challenge = accounts.challenge(&path, Some("invalid_token"), None);
            (
                [(header::WWW_AUTHENTICATE, challenge)],
                problem.into_response(),
            )
                .into_response()
        }
        Err(problem) => problem.into_response(),
    }
}

/// Hold a token to the scopes it was made with, and write down each use of it where its
/// user can read it. An area's routes need `<area>:read` to read and `<area>:write` to
/// change something. A personal token and an outside app's are held alike.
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
        let challenge = accounts.challenge(
            request.uri().path(),
            Some("insufficient_scope"),
            Some(&scope),
        );
        let refused = Problem::new(
            StatusCode::FORBIDDEN,
            "request.scope_required",
            "This token was not made for this.",
        )
        .with("scope", scope);
        return ([(header::WWW_AUTHENTICATE, challenge)], refused).into_response();
    }
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str);
    let action = format!("{} {route}", request.method());
    let holder = if request.extensions().get::<ThroughApp>().is_some() {
        "app"
    } else {
        "token"
    };
    match accounts
        .record_access(actor.user, holder, *token_id, &action)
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
    /// The session, as ending it names it.
    pub session_id: Uuid,
    /// `browser` or `device`.
    pub kind: String,
    /// How the user proved who they are: `passkey` or `email_link`.
    pub method: String,
    /// The client the session began in, as it named itself.
    pub user_agent: String,
    /// The network the session began from, with the address's last part removed.
    pub ip_prefix: Option<String>,
    /// When the session began.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the user last proved who they are in this session.
    #[serde(with = "time::serde::rfc3339")]
    pub authenticated_at: OffsetDateTime,
    /// When the session was last used, to the minute.
    #[serde(with = "time::serde::rfc3339")]
    pub last_seen_at: OffsetDateTime,
    /// When the session ends, however much it is used.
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

/// The places the user is signed in. An outside app's sessions are listed with its grant.
async fn sessions(tx: &mut Tx, actor: &Actor) -> Result<Vec<SessionView>> {
    let current = session_of(actor)?;
    Ok(sqlx::query_as!(
        SessionView,
        r#"SELECT session_id, kind, method, user_agent, ip_prefix, created_at, authenticated_at,
                  last_seen_at, expires_at, session_id = $2 AS "current!"
           FROM sessions
           WHERE user_id = $1 AND kind <> 'app' AND least(expires_at, idle_until) > now()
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
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    end(
        &mut tx,
        actor.user,
        session_of(&actor)?,
        "signed_out",
        &client,
    )
    .await?;
    tx.commit().await?;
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
    params(("session_id" = Uuid, Path, description = "The session to end."), Key),
    responses((status = 204))
)]
pub(crate) async fn end_session(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    InPath(session_id): InPath<Uuid>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let ended = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move { end(tx, user, session_id, "session_ended", &client).await })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(ended)
}

/// End one of the user's own sessions, in a transaction that acts for them. An app's
/// sessions end with its grant instead.
async fn end(
    tx: &mut Tx,
    user: UserId,
    session_id: Uuid,
    event: &str,
    client: &Client,
) -> Result<()> {
    let ended = sqlx::query!(
        "DELETE FROM sessions WHERE session_id = $1 AND kind <> 'app'",
        session_id
    )
    .execute(&mut **tx)
    .await?;
    if ended.rows_affected() == 0 {
        return Err(Problem::not_found());
    }
    let detail = serde_json::json!({ "session_id": session_id });
    events::record(tx, user, event, Some(client), detail).await
}

/// What a device sends for a new access token.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Refresh {
    /// The refresh token the device was last given.
    pub refresh_token: String,
}

/// Trade a device's refresh token for a new access token and a new refresh token. The old
/// refresh token stops working, and sending it again ends the session.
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
    let rotated = accounts
        .rotate(&body.refresh_token, Holder::Device, None, &[])
        .await?
        .map_err(|_| {
            Problem::new(
                StatusCode::UNAUTHORIZED,
                "accounts.refresh_refused",
                "Sign in again.",
            )
        })?;
    Ok(Json(SessionStarted {
        user_id: rotated.user,
        session_id: rotated.session_id,
        refresh_token: Some(rotated.refresh),
        access_token: Some(rotated.access),
        access_expires_in: Some(accounts.inner.settings.access_lifetime.whole_seconds()),
    }))
}
