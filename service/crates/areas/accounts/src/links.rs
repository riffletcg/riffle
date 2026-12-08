//! Signing in by a link sent to an address of email.
//!
//! A link works once, for a few minutes, and only in the browser or device that asked for
//! it: asking leaves a second secret there, and the link is refused without it. Opening a
//! link signs its holder in and does nothing else. An address nobody has an account for gets
//! a link too, which makes the account, so asking never says whether an address is known.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::request::{Body, Client, cookie};
use riffle_service_kernel::{Actor, Problem, Result, Tx, UserId, db, problem, secret};
use riffle_service_limits::address_subject;
use riffle_service_mail::Message;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::sessions::{ClientKind, LINK_COOKIE, SessionStarted, set_cookie};
use crate::{Accounts, events, shape};

const LINK: &str = "rfl";
const BINDER: &str = "rfb";

/// A request for a link.
#[derive(Debug, Deserialize, ToSchema)]
pub struct LinkRequest {
    /// The address to send the link to.
    pub email: String,
    /// Whether a browser or an app asks, which decides where the binder is kept.
    #[serde(default)]
    pub client: ClientKind,
}

/// What a client is told when a link has been sent.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct LinkRequested {
    /// For a device: the secret it must send back with the link. A browser holds it in a
    /// cookie.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binder: Option<String>,
}

/// A link being opened.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Redeem {
    /// The token in the link.
    pub token: String,
    /// For a device: the binder it was given when it asked.
    pub binder: Option<String>,
    /// The age, in years, of someone making a new account.
    pub age: Option<u8>,
    /// Whether a browser or an app opens the link, which decides how its session is held.
    #[serde(default)]
    pub client: ClientKind,
}

impl Accounts {
    pub(crate) async fn limit_sign_in(&self, client: &Client) -> Result<()> {
        let limit = &self.inner.settings.sign_in_per_address;
        self.inner
            .limiter
            .check(limit, &address_subject(client))
            .await?;
        Ok(())
    }

    /// Send a link to an address, and return the binder for whoever asked.
    pub(crate) async fn send_link(
        &self,
        email: &str,
        purpose: &str,
        user: Option<UserId>,
    ) -> Result<String> {
        if !self.inner.mailer.sends() {
            return Err(riffle_service_mail::off());
        }
        let settings = &self.inner.settings;
        self.inner
            .limiter
            .check(&settings.links_per_email, &secret::digest(email))
            .await?;
        let (token, binder) = (secret::generate(LINK), secret::generate(BINDER));
        let mut tx = self.inner.db.begin().await?;
        sqlx::query!(
            "INSERT INTO email_links (link_sha256, binder_sha256, email, purpose, user_id, expires_at) \
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(secs => $6))",
            secret::digest(&token),
            secret::digest(&binder),
            email,
            purpose,
            user.map(|user| user.0),
            settings.link_lifetime.as_seconds_f64(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut link = settings
            .origin
            .join("/sign-in/link")
            .map_err(Problem::internal)?;
        link.query_pairs_mut().append_pair("token", &token);
        let minutes = settings.link_lifetime.whole_minutes();
        self.inner
            .mailer
            .send(Message {
                to: email.to_owned(),
                subject: "Your Riffle sign-in link".to_owned(),
                text: format!(
                    "Open this link in the browser or app you asked from. It works once, for {minutes} minutes.\n\n\
                     {link}\n\n\
                     If you did not ask for it, ignore this email: nobody can use the link from anywhere else."
                ),
            })
            .await?;
        Ok(binder)
    }

    async fn user_with_email(&self, tx: &mut Tx, email: &str) -> Result<Option<UserId>> {
        db::present(tx, &secret::digest(email)).await?;
        let user = sqlx::query_scalar!("SELECT user_id FROM users WHERE email = $1", email)
            .fetch_optional(&mut **tx)
            .await?;
        Ok(user.map(UserId))
    }
}

/// What a response says when a link has been sent: the binder, in a cookie or in the body.
pub(crate) fn link_sent(kind: ClientKind, binder: String, lifetime: time::Duration) -> Response {
    match kind {
        ClientKind::Browser => {
            let cookie = [(
                header::SET_COOKIE,
                set_cookie(LINK_COOKIE, &binder, lifetime),
            )];
            (
                StatusCode::ACCEPTED,
                cookie,
                Json(LinkRequested { binder: None }),
            )
                .into_response()
        }
        ClientKind::Device => (
            StatusCode::ACCEPTED,
            Json(LinkRequested {
                binder: Some(binder),
            }),
        )
            .into_response(),
    }
}

/// Ask for a link to sign in with, or to make an account with.
#[utoipa::path(
    post,
    path = "/email-links",
    tag = "accounts",
    request_body = LinkRequest,
    responses((status = 202, body = LinkRequested, description = "A link was sent."))
)]
pub(crate) async fn request_link(
    State(accounts): State<Accounts>,
    client: Client,
    Body(body): Body<LinkRequest>,
) -> Result<Response> {
    let email = shape::email(&body.email)?;
    accounts.limit_sign_in(&client).await?;
    let mut tx = accounts.inner.db.begin().await?;
    let user = accounts.user_with_email(&mut tx, &email).await?;
    tx.commit().await?;
    let purpose = if user.is_some() { "sign_in" } else { "sign_up" };
    let binder = accounts.send_link(&email, purpose, user).await?;
    Ok(link_sent(
        body.client,
        binder,
        accounts.inner.settings.link_lifetime,
    ))
}

/// Open a link: sign in, make the account the link was sent for, or confirm a new address.
#[utoipa::path(
    post,
    path = "/email-links/redeem",
    tag = "accounts",
    request_body = Redeem,
    responses(
        (status = 200, body = SessionStarted, description = "Signed in. A browser is also given its cookie."),
        (status = 204, description = "The account's new address is confirmed.")
    )
)]
pub(crate) async fn redeem_link(
    State(accounts): State<Accounts>,
    actor: Option<Actor>,
    client: Client,
    headers: HeaderMap,
    Body(body): Body<Redeem>,
) -> Result<Response> {
    accounts.limit_sign_in(&client).await?;
    let digest = secret::digest(&body.token);
    let mut tx = accounts.inner.db.presenting(&digest).await?;
    let link = sqlx::query!(
        "SELECT binder_sha256, email, purpose, user_id FROM email_links \
         WHERE link_sha256 = $1 AND used_at IS NULL AND expires_at > now() FOR UPDATE",
        digest
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        Problem::invalid(
            "accounts.link_invalid",
            "This link was used, has run out, or was never sent.",
        )
    })?;

    let binder = body
        .binder
        .as_deref()
        .or_else(|| cookie(&headers, LINK_COOKIE));
    if binder.map(secret::digest).as_deref() != Some(link.binder_sha256.as_str()) {
        return Err(Problem::new(
            StatusCode::FORBIDDEN,
            "accounts.link_elsewhere",
            "Open the link in the browser or app that asked for it.",
        ));
    }
    let minimum = accounts.inner.settings.minimum_age;
    if link.purpose == "sign_up" && body.age.is_none() {
        // Nothing is used up: the same link is sent again with an age.
        return Err(Problem::invalid(
            "accounts.age_required",
            "Say how old you are to make an account.",
        ));
    }
    sqlx::query!(
        "UPDATE email_links SET used_at = now() WHERE link_sha256 = $1",
        digest
    )
    .execute(&mut *tx)
    .await?;

    let user = match (link.purpose.as_str(), link.user_id) {
        ("change_email", Some(user)) => {
            if actor.as_ref().map(|actor| actor.user.0) != Some(user) {
                return Err(Problem::forbidden());
            }
            let user = UserId(user);
            db::act(&mut tx, user, user.into()).await?;
            let changed = sqlx::query!(
                "UPDATE users SET email = $2 WHERE user_id = $1",
                user.0,
                link.email
            )
            .execute(&mut *tx)
            .await;
            if changed.as_ref().is_err_and(problem::is_unique_violation) {
                return Err(Problem::conflict(
                    "accounts.email_taken",
                    "Another account has this address.",
                ));
            }
            changed?;
            events::record(
                &mut tx,
                user,
                "email_changed",
                Some(&client),
                serde_json::json!({}),
            )
            .await?;
            tx.commit().await?;
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
        ("sign_in", Some(user)) => UserId(user),
        _ => match accounts.user_with_email(&mut tx, &link.email).await? {
            // Two links were sent before either was opened, and the other made the account.
            Some(user) => user,
            None if body.age.is_some_and(|age| age < minimum) => {
                tx.commit().await?;
                return Err(Problem::new(
                    StatusCode::FORBIDDEN,
                    "accounts.too_young",
                    "You are not old enough to have an account.",
                )
                .with("minimum_age", minimum));
            }
            None => {
                let user = UserId::new();
                db::act(&mut tx, user, user.into()).await?;
                sqlx::query!(
                    "INSERT INTO users (user_id, email) VALUES ($1, $2)",
                    user.0,
                    link.email
                )
                .execute(&mut *tx)
                .await?;
                sqlx::query!(
                    "INSERT INTO spaces (space_id, owner_id) VALUES ($1, $1)",
                    user.0
                )
                .execute(&mut *tx)
                .await?;
                riffle_service_outbox::publish(
                    &mut tx,
                    "accounts.user_created",
                    Some(user),
                    &serde_json::json!({}),
                )
                .await?;
                user
            }
        },
    };
    let signed_in = accounts
        .sign_in(
            &mut tx,
            user,
            actor.as_ref(),
            body.client,
            "email_link",
            &client,
        )
        .await?;
    tx.commit().await?;
    Ok(signed_in.into_response())
}
