//! The account as its owner sees it, and the few settings of the space their things are in.

use axum::Json;
use axum::extract::State;
use axum::response::Response;
use riffle_service_kernel::request::{Body, Client};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, TrustLevel, UserId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::links::link_sent;
use crate::sessions::ClientKind;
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
    pub user_id: UserId,
    pub space_id: SpaceId,
    pub email: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub trust_level: TrustLevel,
    pub supporter: bool,
    pub staff: bool,
    /// Whether the account's keys have been made, which a device does once.
    pub has_keys: bool,
    pub passkeys: i64,
    pub space: SpaceSettings,
}

/// A new address for the account.
#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailChange {
    pub email: String,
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
                  s.kind, s.home_currency, s.jurisdiction, s.cost_method, s.printing_rule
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
    }))
}

fn code(name: &str, value: &str, length: usize) -> Result<()> {
    if value.len() == length && value.chars().all(|letter| letter.is_ascii_uppercase()) {
        Ok(())
    } else {
        Err(shape::malformed(name))
    }
}

/// Replace the settings of the user's space.
#[utoipa::path(
    put,
    path = "/space",
    tag = "accounts",
    request_body = SpaceSettings,
    responses((status = 200, body = SpaceSettings))
)]
pub(crate) async fn update_space(
    State(accounts): State<Accounts>,
    actor: Actor,
    Body(body): Body<SpaceSettings>,
) -> Result<Json<SpaceSettings>> {
    code("home_currency", &body.home_currency, 3)?;
    if let Some(jurisdiction) = &body.jurisdiction {
        code("jurisdiction", jurisdiction, 2)?;
    }
    if !matches!(body.kind.as_str(), "personal" | "business") {
        return Err(shape::malformed("kind"));
    }
    let cost_method = body
        .cost_method
        .as_deref()
        .map(|method| shape::label("cost_method", method))
        .transpose()?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "UPDATE spaces SET kind = $2, home_currency = $3, jurisdiction = $4, cost_method = $5, printing_rule = $6 \
         WHERE space_id = $1",
        actor.space.0,
        body.kind,
        body.home_currency,
        body.jurisdiction,
        cost_method,
        body.printing_rule
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(body))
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
