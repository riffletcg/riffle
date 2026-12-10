//! Becoming a supporter: a payment made on the provider's own page, which the provider then
//! reports. The service never sees a card and never holds money; what it keeps is the mark
//! on the account. Every feature stays free, so the mark changes nothing a supporter can do.
//!
//! A copy of the service with no payment provider answers that it takes no payments.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::Body;
use riffle_service_kernel::{Actor, Problem, Result};
use riffle_service_payments::{Asked, Checkout, Payments};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use utoipa::ToSchema;

use crate::Accounts;

/// The ways to support Riffle.
const PLANS: &[&str] = &["supporter.once", "supporter.monthly"];

/// The header a provider signs its message in.
pub const SIGNATURE: &str = "payment-signature";

/// A payment to start.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Support {
    /// `supporter.once` or `supporter.monthly`.
    pub plan: String,
    /// In the smallest unit of the currency.
    pub amount: u64,
    /// An ISO 4217 code.
    pub currency: String,
}

fn provider(accounts: &Accounts) -> Result<Arc<dyn Payments>> {
    accounts.inner.payments.clone().ok_or_else(|| {
        Problem::unavailable(
            "accounts.payments_off",
            "This copy of the service takes no payments.",
        )
    })
}

/// Start a payment to become a supporter, and say where to make it.
#[utoipa::path(post, path = "/supporter/checkouts", tag = "accounts", params(Key),
    request_body = Support, responses((status = 201, body = Checkout)))]
pub(crate) async fn start(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    Body(support): Body<Support>,
) -> Result<Response> {
    let payments = provider(&accounts)?;
    let currency_code = support.currency.len() == 3
        && support
            .currency
            .chars()
            .all(|letter| letter.is_ascii_uppercase());
    if !PLANS.contains(&support.plan.as_str()) || support.amount == 0 || !currency_code {
        return Err(Problem::invalid(
            "accounts.support_invalid",
            "A payment names a plan, an amount above nothing, and a currency.",
        ));
    }
    // The provider's checkout is outside the transaction, which holds only the key and its
    // answer: a checkout started and then lost is never paid, so nothing is taken twice.
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let started = once(
        &mut tx,
        &actor,
        &key,
        support,
        StatusCode::CREATED,
        move |_tx, support| {
            Box::pin(async move {
                let asked = Asked {
                    user,
                    plan: support.plan,
                    amount: support.amount,
                    currency: support.currency,
                };
                payments.checkout(&asked).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(started)
}

/// What the provider says was paid, signed with the secret the two share. The account that
/// paid is marked as a supporter.
#[utoipa::path(post, path = "/supporter/payments", tag = "accounts",
    request_body(content = String, content_type = "application/octet-stream"),
    params(("payment-signature" = String, Header, description = "The provider's signature of the body.")),
    responses((status = 204)))]
pub(crate) async fn paid(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    message: Bytes,
) -> Result<StatusCode> {
    let payments = provider(&accounts)?;
    let signature = headers
        .get(SIGNATURE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let Some(paid) = payments.confirmed(&message, signature).await? else {
        return Err(Problem::invalid(
            "accounts.payment_unknown",
            "This is not a payment the provider reported.",
        ));
    };
    let user = paid.asked.user;
    let mut tx = accounts.inner.db.acting(user, user.into()).await?;
    sqlx::query!(
        "UPDATE users SET supporter = true WHERE user_id = $1 AND deleted_at IS NULL",
        user.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
