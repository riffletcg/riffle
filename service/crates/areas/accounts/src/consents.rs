//! What a user has agreed to, by purpose, with the version of the words they agreed to.
//! Taking an agreement back is as short as giving it, and is kept as a date, not a deletion.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, CONSENT_REVOKED, Problem, Result, Tx, UserId};
use riffle_service_outbox::publish;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Accounts, shape};

/// The purposes a user can agree to. `server_readable:` is followed by the set of data the
/// service may then read, and `share_with_riffle:` by the kind of data shared with Riffle's
/// database, each a switch of its own.
const PURPOSES: &[&str] = &["miss_report", "photo_release", "public_profile"];
pub(crate) const SERVER_READABLE: &str = "server_readable:";

/// The set of data a person lets a model read, which is their lists: their consent is
/// `server_readable:lists_for_models`, apart from the consent that lets the service keep
/// their lists readable at all (ADR 0038, ADR 0054). The consent names the model's provider,
/// so it cannot be given while none is configured.
pub const LISTS_FOR_MODELS: &str = "lists_for_models";

fn is_purpose(purpose: &str) -> bool {
    PURPOSES.contains(&purpose)
        || riffle_service_consented::is_purpose(purpose)
        || purpose.strip_prefix(SERVER_READABLE).is_some_and(|set| {
            !set.is_empty()
                && set
                    .chars()
                    .all(|letter| letter.is_ascii_lowercase() || letter == '_')
        })
}

/// An agreement being given.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Grant {
    /// The purpose agreed to: `miss_report`, `photo_release`, `public_profile`,
    /// `share_with_riffle:<kind>`, or `server_readable:<set>`.
    pub purpose: String,
    /// The version of the words shown to the user.
    pub text_version: String,
}

/// One agreement, in force or taken back.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ConsentView {
    /// The agreement, as it is kept; a new one is made after it is taken back.
    pub consent_id: Uuid,
    /// The purpose agreed to.
    pub purpose: String,
    /// The version of the words the user agreed to.
    pub text_version: String,
    /// When the user agreed to these words.
    #[serde(with = "time::serde::rfc3339")]
    pub granted_at: OffsetDateTime,
    /// When the user took the agreement back, if they have.
    #[serde(with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
}

/// Everything the user has agreed to, and what they took back.
#[utoipa::path(get, path = "/consents", tag = "accounts", responses((status = 200, body = [ConsentView])))]
pub(crate) async fn list_consents(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<ConsentView>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let consents = sqlx::query_as!(
        ConsentView,
        "SELECT consent_id, purpose, text_version, granted_at, revoked_at FROM consents \
         WHERE user_id = $1 ORDER BY consent_id",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(consents))
}

/// Agree to a purpose. Agreeing again to the same words changes nothing.
#[utoipa::path(
    post,
    path = "/consents",
    tag = "accounts",
    params(Key),
    request_body = Grant,
    responses((status = 200, body = ConsentView))
)]
pub(crate) async fn grant_consent(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    Body(body): Body<Grant>,
) -> Result<Response> {
    if !is_purpose(&body.purpose) {
        return Err(Problem::invalid(
            "accounts.purpose_unknown",
            "There is no such purpose to agree to.",
        ));
    }
    let for_models = body
        .purpose
        .strip_prefix(SERVER_READABLE)
        .is_some_and(|set| set == LISTS_FOR_MODELS);
    if for_models && accounts.inner.settings.model_provider.is_none() {
        return Err(Problem::unavailable(
            "accounts.purpose_unavailable",
            "Riffle has no model provider, so nothing can read your lists to make suggestions.",
        ));
    }
    let text_version = shape::label("text_version", &body.text_version)?;
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let consent = once(
        &mut tx,
        &actor,
        &key,
        body,
        StatusCode::OK,
        move |tx, body| {
            Box::pin(async move { agree(tx, user, &body.purpose, &text_version, true).await })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(consent)
}

/// Record that a user agreed to a purpose, in a transaction that acts for them, and tell
/// whoever acts on it. Agreeing again to the same words changes nothing. `by_user` is whether
/// the user agreed to the purpose itself, rather than only as part of a grant to an app,
/// which revoking the grant would then take back.
pub(crate) async fn agree(
    tx: &mut Tx,
    user: UserId,
    purpose: &str,
    text_version: &str,
    by_user: bool,
) -> Result<ConsentView> {
    let consent = sqlx::query_as!(
        ConsentView,
        "INSERT INTO consents (consent_id, user_id, purpose, text_version, by_user) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (user_id, purpose) WHERE revoked_at IS NULL DO UPDATE SET \
             granted_at = CASE WHEN consents.text_version = EXCLUDED.text_version \
                               THEN consents.granted_at ELSE now() END, \
             text_version = EXCLUDED.text_version, \
             by_user = consents.by_user OR EXCLUDED.by_user \
         RETURNING consent_id, purpose, text_version, granted_at, revoked_at",
        Uuid::now_v7(),
        user.0,
        purpose,
        text_version,
        by_user
    )
    .fetch_one(&mut **tx)
    .await?;
    let payload = serde_json::json!({ "purpose": consent.purpose });
    publish(tx, "accounts.consent_granted", Some(user), &payload).await?;
    Ok(consent)
}

/// Take an agreement back.
#[utoipa::path(
    delete,
    path = "/consents/{purpose}",
    tag = "accounts",
    params(("purpose" = String, Path, description = "The purpose agreed to."), Key),
    responses((status = 204))
)]
pub(crate) async fn revoke_consent(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    InPath(purpose): InPath<String>,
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
                let purposes = [purpose];
                if take_back(tx, user, &purposes, false).await?.is_empty() {
                    return Err(Problem::not_found());
                }
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(revoked)
}

/// Take back a user's agreements to purposes, in a transaction that acts for them, and tell
/// whoever acts on each. With `apps_only`, only those no agreement of the user's own holds.
/// Returns the purposes taken back.
pub(crate) async fn take_back(
    tx: &mut Tx,
    user: UserId,
    purposes: &[String],
    apps_only: bool,
) -> Result<Vec<String>> {
    let taken = sqlx::query_scalar!(
        "UPDATE consents SET revoked_at = now() \
         WHERE user_id = $1 AND purpose = ANY($2) AND revoked_at IS NULL AND NOT ($3 AND by_user) \
         RETURNING purpose",
        user.0,
        purposes,
        apps_only
    )
    .fetch_all(&mut **tx)
    .await?;
    for purpose in &taken {
        let payload = serde_json::json!({ "purpose": purpose });
        publish(tx, CONSENT_REVOKED, Some(user), &payload).await?;
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_purpose_is_one_of_the_named_ones_or_names_a_set_the_service_may_read() {
        for purpose in [
            "share_with_riffle:lists",
            "public_profile",
            "server_readable:price_alerts",
        ] {
            assert!(is_purpose(purpose), "{purpose}");
        }
        for purpose in [
            "",
            "marketing",
            "share_with_riffle",
            "server_readable:",
            "server_readable:Price Alerts",
        ] {
            assert!(!is_purpose(purpose), "{purpose}");
        }
    }
}
