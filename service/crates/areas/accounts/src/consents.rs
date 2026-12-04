//! What a user has agreed to, by purpose, with the version of the words they agreed to.
//! Taking an agreement back is as short as giving it, and is kept as a date, not a deletion.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result};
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
const SERVER_READABLE: &str = "server_readable:";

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
#[derive(Debug, Deserialize, ToSchema)]
pub struct Grant {
    pub purpose: String,
    /// The version of the words shown to the user.
    pub text_version: String,
}

/// One agreement, in force or taken back.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ConsentView {
    pub consent_id: Uuid,
    pub purpose: String,
    pub text_version: String,
    #[serde(with = "time::serde::rfc3339")]
    pub granted_at: OffsetDateTime,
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
    request_body = Grant,
    responses((status = 200, body = ConsentView))
)]
pub(crate) async fn grant_consent(
    State(accounts): State<Accounts>,
    actor: Actor,
    Body(body): Body<Grant>,
) -> Result<Json<ConsentView>> {
    if !is_purpose(&body.purpose) {
        return Err(Problem::invalid(
            "accounts.purpose_unknown",
            "There is no such purpose to agree to.",
        ));
    }
    let text_version = shape::label("text_version", &body.text_version)?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let consent = sqlx::query_as!(
        ConsentView,
        "INSERT INTO consents (consent_id, user_id, purpose, text_version) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (user_id, purpose) WHERE revoked_at IS NULL DO UPDATE SET \
             granted_at = CASE WHEN consents.text_version = EXCLUDED.text_version \
                               THEN consents.granted_at ELSE now() END, \
             text_version = EXCLUDED.text_version \
         RETURNING consent_id, purpose, text_version, granted_at, revoked_at",
        Uuid::now_v7(),
        actor.user.0,
        body.purpose,
        text_version
    )
    .fetch_one(&mut *tx)
    .await?;
    let payload = serde_json::json!({ "purpose": consent.purpose });
    publish(
        &mut tx,
        "accounts.consent_granted",
        Some(actor.user),
        &payload,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(consent))
}

/// Take an agreement back.
#[utoipa::path(
    delete,
    path = "/consents/{purpose}",
    tag = "accounts",
    params(("purpose" = String, Path, description = "The purpose agreed to.")),
    responses((status = 204))
)]
pub(crate) async fn revoke_consent(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(purpose): InPath<String>,
) -> Result<StatusCode> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let revoked = sqlx::query!(
        "UPDATE consents SET revoked_at = now() WHERE user_id = $1 AND purpose = $2 AND revoked_at IS NULL",
        actor.user.0,
        purpose
    )
    .execute(&mut *tx)
    .await?;
    if revoked.rows_affected() == 0 {
        return Err(Problem::not_found());
    }
    let payload = serde_json::json!({ "purpose": purpose });
    publish(
        &mut tx,
        "accounts.consent_revoked",
        Some(actor.user),
        &payload,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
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
