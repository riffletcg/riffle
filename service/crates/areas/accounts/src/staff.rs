//! What staff may do to an account: read the little the service knows of it, and close it.
//! Staff rights need a staff account signed in with a passkey, and each use is written to
//! the access log of the account it touched before anything is returned.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::request::InPath;
use riffle_service_kernel::{Actor, Problem, Result, UserId};

use crate::{Account, Accounts};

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

/// Close an account, which erases it as its owner's own request would.
#[utoipa::path(
    post,
    path = "/staff/users/{user_id}/close",
    tag = "accounts",
    params(("user_id" = UserId, Path, description = "The account.")),
    responses((status = 204))
)]
pub(crate) async fn close_account(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(user): InPath<UserId>,
) -> Result<StatusCode> {
    accounts.as_staff(&actor, user, "close account").await?;
    accounts.erase_account(user).await?;
    Ok(StatusCode::NO_CONTENT)
}
