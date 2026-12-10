//! The account as its owner sees it, and the few settings of the space their things are in.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, Client};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, TrustLevel, UserId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::links::link_sent;
use crate::sessions::ClientKind;
use crate::staff::Closure;
use crate::{Accounts, shape};

/// The settings of a space.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SpaceSettings {
    /// `personal` or `business`.
    pub kind: String,
    /// The currency money is shown in, as an ISO 4217 code.
    pub home_currency: String,
    /// Where the owner pays tax, as an ISO 3166 code.
    pub jurisdiction: Option<String>,
    /// How the cost of a sold card is worked out.
    pub cost_method: Option<String>,
    /// Which printing stands for a card when none is chosen.
    #[schema(value_type = Option<Object>)]
    pub printing_rule: Option<Value>,
}

/// The signed-in account.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Me {
    /// The account's id.
    pub user_id: UserId,
    /// The account's own space, which holds its private data.
    pub space_id: SpaceId,
    /// The address sign-in links are sent to.
    pub email: String,
    /// When the account was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// How far the account is trusted with text other people see.
    pub trust_level: TrustLevel,
    /// Whether the account has supported Riffle, which changes nothing it can do.
    pub supporter: bool,
    /// Whether the account is staff.
    pub staff: bool,
    /// Whether the account's keys have been made, which a device does once.
    pub has_keys: bool,
    /// How many passkeys can sign the account in.
    pub passkeys: i64,
    /// The settings of the account's space.
    pub space: SpaceSettings,
    /// Set when staff closed the account: why, and until when its owner may export it.
    pub closure: Option<Closure>,
}

/// A new address for the account.
#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailChange {
    /// The new address, which a link is sent to before anything changes.
    pub email: String,
    /// Whether a browser or an app asks, which decides where the link's binder is kept.
    #[serde(default)]
    pub client: ClientKind,
}

/// The signed-in account.
#[utoipa::path(get, path = "/me", tag = "accounts", responses((status = 200, body = Me)))]
pub(crate) async fn me(State(accounts): State<Accounts>, actor: Actor) -> Result<Json<Me>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let row = sqlx::query!(
        r#"SELECT u.email, u.created_at, u.trust_level, u.supporter, u.staff,
                  EXISTS (SELECT FROM account_keys k WHERE k.user_id = u.user_id) AS "has_keys!",
                  (SELECT count(*) FROM passkeys p WHERE p.user_id = u.user_id) AS "passkeys!",
                  s.kind, s.home_currency, s.jurisdiction, s.cost_method, s.printing_rule,
                  u.closed_at, u.closed_reason, u.erase_after
           FROM users u JOIN spaces s ON s.owner_id = u.user_id
           WHERE u.user_id = $1"#,
        actor.user.0
    )
    .fetch_one(&mut *tx)
    .await?;
    Ok(Json(Me {
        user_id: actor.user,
        space_id: actor.space,
        email: row.email.ok_or_else(Problem::unauthenticated)?,
        created_at: row.created_at,
        trust_level: TrustLevel(row.trust_level),
        supporter: row.supporter,
        staff: row.staff,
        has_keys: row.has_keys,
        passkeys: row.passkeys,
        space: SpaceSettings {
            kind: row.kind,
            home_currency: row.home_currency,
            jurisdiction: row.jurisdiction,
            cost_method: row.cost_method,
            printing_rule: row.printing_rule,
        },
        closure: match (row.closed_at, row.closed_reason, row.erase_after) {
            (Some(closed_at), Some(reason), Some(export_until)) => Some(Closure {
                closed_at,
                reason,
                export_until,
            }),
            _ => None,
        },
    }))
}

fn code(name: &str, value: &str, length: usize) -> Result<()> {
    if value.len() == length && value.chars().all(|letter| letter.is_ascii_uppercase()) {
        Ok(())
    } else {
        Err(Problem::field_malformed(name))
    }
}

/// Replace the settings of the user's space.
#[utoipa::path(
    put,
    path = "/space",
    tag = "accounts",
    params(Key),
    request_body = SpaceSettings,
    responses((status = 200, body = SpaceSettings))
)]
pub(crate) async fn update_space(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    Body(body): Body<SpaceSettings>,
) -> Result<Response> {
    code("home_currency", &body.home_currency, 3)?;
    if let Some(jurisdiction) = &body.jurisdiction {
        code("jurisdiction", jurisdiction, 2)?;
    }
    if !matches!(body.kind.as_str(), "personal" | "business") {
        return Err(Problem::field_malformed("kind"));
    }
    let cost_method = body
        .cost_method
        .as_deref()
        .map(|method| shape::label("cost_method", method))
        .transpose()?;
    let space = actor.space;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let updated = once(&mut tx, &actor, &key, body, StatusCode::OK, move |tx, body| {
        Box::pin(async move {
            sqlx::query!(
                "UPDATE spaces SET kind = $2, home_currency = $3, jurisdiction = $4, cost_method = $5, printing_rule = $6 \
                 WHERE space_id = $1",
                space.0,
                body.kind,
                body.home_currency,
                body.jurisdiction,
                cost_method,
                body.printing_rule
            )
            .execute(&mut **tx)
            .await?;
            Ok(body)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(updated)
}

/// Ask to change the account's address. A link goes to the new address, and the address
/// changes when the link is opened in this browser or device while signed in.
#[utoipa::path(
    post,
    path = "/email",
    tag = "accounts",
    request_body = EmailChange,
    responses((status = 202, body = crate::links::LinkRequested, description = "A link was sent to the new address."))
)]
pub(crate) async fn change_email(
    State(accounts): State<Accounts>,
    actor: Actor,
    client: Client,
    Body(body): Body<EmailChange>,
) -> Result<Response> {
    accounts.fresh(&actor)?;
    accounts.limit_sign_in(&client).await?;
    let email = shape::email(&body.email)?;
    let binder = accounts
        .send_link(&email, "change_email", Some(actor.user))
        .await?;
    Ok(link_sent(
        body.client,
        binder,
        accounts.inner.settings.link_lifetime,
    ))
}
