//! What staff may do to an account: read the little the service knows of it, and close it,
//! saying why; and to an app that registered itself: mark it checked, or not. Staff rights need a staff
//! account signed in with a passkey, and each use on an account is written to the access log
//! of the account it touched before anything is returned.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use riffle_service_mail::Message;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;

use crate::{Account, Accounts, events};

impl Accounts {
    async fn as_staff(&self, actor: &Actor, subject: UserId, action: &str) -> Result<Account> {
        if !actor.is_staff() {
            return Err(Problem::forbidden());
        }
        let account = self
            .account(subject)
            .await?
            .ok_or_else(Problem::not_found)?;
        self.record_staff_access(actor.user, subject, action)
            .await?;
        tracing::info!(target: "riffle::staff", staff = %actor.user, subject = %subject, action);
        Ok(account)
    }
}

/// What the service knows of an account, for staff.
#[utoipa::path(
    get,
    path = "/staff/users/{user_id}",
    tag = "accounts",
    params(("user_id" = UserId, Path, description = "The account.")),
    responses((status = 200, body = Account))
)]
pub(crate) async fn read_account(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(user): InPath<UserId>,
) -> Result<Json<Account>> {
    Ok(Json(accounts.as_staff(&actor, user, "read account").await?))
}

/// How long a closed account's owner may still sign in and export their data, before it is
/// erased as their own request would erase it.
pub const CLOSED_EXPORT_FOR: Duration = Duration::days(30);

/// Why staff close an account, which its owner is told.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Closing {
    /// The part of the content policy or the law the account broke, in a sentence or two.
    pub reason: String,
}

/// An account staff closed, as its owner reads it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Closure {
    #[serde(with = "time::serde::rfc3339")]
    pub closed_at: OffsetDateTime,
    /// Why staff closed it.
    pub reason: String,
    /// Until when its owner may still sign in and export their data, after which the account
    /// is erased.
    #[serde(with = "time::serde::rfc3339")]
    pub export_until: OffsetDateTime,
}

/// The most characters of a closure's reason.
const REASON_MOST: usize = 2000;

/// Close an account that breaks the content policy or the law. Its owner is told why, by
/// email when Riffle sends any, and when they sign in; they may still read the account and
/// export their data for thirty days, and do nothing else, and then it is erased.
#[utoipa::path(
    post,
    path = "/staff/users/{user_id}/close",
    tag = "accounts",
    params(("user_id" = UserId, Path, description = "The account.")),
    request_body = Closing,
    responses((status = 200, body = Closure))
)]
pub(crate) async fn close_account(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(user): InPath<UserId>,
    Body(body): Body<Closing>,
) -> Result<Json<Closure>> {
    let reason = bounded("reason", &body.reason, REASON_MOST)?;
    accounts.as_staff(&actor, user, "close account").await?;
    let closed_at = OffsetDateTime::now_utc();
    let export_until = closed_at + CLOSED_EXPORT_FOR;
    let mut tx = accounts.inner.db.acting(user, user.into()).await?;
    let email = sqlx::query_scalar!(
        "UPDATE users SET closed_at = $2, closed_reason = $3, erase_after = $4 \
         WHERE user_id = $1 AND deleted_at IS NULL AND closed_at IS NULL RETURNING email",
        user.0,
        closed_at,
        reason,
        export_until
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        Problem::conflict("accounts.already_closed", "This account is closed already.")
    })?;
    events::record(
        &mut tx,
        user,
        "closed",
        None,
        serde_json::json!({ "reason": reason }),
    )
    .await?;
    tx.commit().await?;
    if let (Some(to), true) = (email, accounts.inner.mailer.sends()) {
        let text = format!(
            "Riffle closed your account, because:\n\n{reason}\n\nYou can still sign in to \
             export your data until {}. After that the account and everything in it is erased.\n",
            export_until.date()
        );
        let message = Message {
            to,
            subject: "Your Riffle account is closed".to_owned(),
            text,
        };
        // The closure stands whether or not the email reaches them: they read why when they
        // sign in.
        if let Err(error) = accounts.inner.mailer.send(message).await {
            tracing::warn!(target: "riffle::staff", subject = %user, ?error, "a closure was not emailed");
        }
    }
    Ok(Json(Closure {
        closed_at,
        reason: reason.to_owned(),
        export_until,
    }))
}

/// Whether Riffle has checked an app.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ClientVerification {
    /// True once staff have checked that the app is who its name and home page say.
    pub verified: bool,
}

/// Mark an app that registered itself as checked by Riffle, or not, which the consent page
/// and the list of grants show.
#[utoipa::path(
    put,
    path = "/staff/clients/{client_id}/verification",
    tag = "accounts",
    params(("client_id" = String, Path, description = "The app.")),
    request_body = ClientVerification,
    responses((status = 204))
)]
pub(crate) async fn verify_client(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(client_id): InPath<String>,
    Body(body): Body<ClientVerification>,
) -> Result<StatusCode> {
    if !actor.is_staff() {
        return Err(Problem::forbidden());
    }
    let mut tx = accounts.inner.db.begin().await?;
    let marked = sqlx::query!(
        "UPDATE clients SET verified = $2 WHERE client_id = $1",
        client_id,
        body.verified
    )
    .execute(&mut *tx)
    .await?;
    if marked.rows_affected() == 0 {
        return Err(Problem::not_found());
    }
    tx.commit().await?;
    tracing::info!(target: "riffle::staff", staff = %actor.user, %client_id, verified = body.verified, "marked an app");
    Ok(StatusCode::NO_CONTENT)
}
