//! Passkeys.
//!
//! Every step of the protocol is the passkey library's: this module stores what the library
//! hands it between the two requests of a ceremony, and the credential it returns at the
//! end. A ceremony's state is kept in the database, so any copy of the service can finish
//! what another began.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, Client, InPath};
use riffle_service_kernel::{Actor, Problem, Result, UserId, db, problem, secret};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;
use webauthn_rs::prelude::{
    CreationChallengeResponse, DiscoverableAuthentication, Passkey, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse,
};

use crate::sessions::{ClientKind, SessionStarted};
use crate::{Accounts, events, shape};

const CEREMONY: &str = "rfc";

/// The first half of a ceremony: what the browser passes to its passkey interface, and the
/// name the second half is sent under.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CeremonyStarted<T> {
    /// The name the second half of the ceremony is sent under.
    pub ceremony: String,
    /// The options for `navigator.credentials`, as the WebAuthn standard writes them.
    #[schema(value_type = Object)]
    pub options: T,
}

/// The second half of signing in: what the passkey answered.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AuthenticationFinish {
    /// The name the first half returned.
    pub ceremony: String,
    /// The credential `navigator.credentials.get` returned.
    #[schema(value_type = Object)]
    pub credential: PublicKeyCredential,
    /// Whether a browser or an app signs in, which decides how its session is held.
    #[serde(default)]
    pub client: ClientKind,
}

/// The second half of adding a passkey.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegistrationFinish {
    /// The name the first half returned.
    pub ceremony: String,
    /// What the user calls this passkey, such as the device it is on.
    pub name: String,
    /// The credential `navigator.credentials.create` returned.
    #[schema(value_type = Object)]
    pub credential: RegisterPublicKeyCredential,
}

/// One of a user's passkeys.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PasskeyView {
    /// The credential's id, in base64url.
    pub credential_id: String,
    /// What the user calls the passkey.
    pub name: String,
    /// When the passkey was added.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the passkey last signed the user in.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

fn refused() -> Problem {
    Problem::new(
        StatusCode::UNAUTHORIZED,
        "accounts.passkey_refused",
        "This passkey did not sign you in.",
    )
}

impl Accounts {
    async fn open_ceremony<T: Serialize>(
        &self,
        kind: &str,
        user: Option<UserId>,
        state: &impl Serialize,
        options: T,
    ) -> Result<Json<CeremonyStarted<T>>> {
        let ceremony = secret::generate(CEREMONY);
        let mut tx = self.inner.db.begin().await?;
        sqlx::query!(
            "INSERT INTO ceremonies (ceremony_sha256, kind, user_id, state, expires_at) \
             VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5))",
            secret::digest(&ceremony),
            kind,
            user.map(|user| user.0),
            serde_json::to_value(state).map_err(Problem::internal)?,
            self.inner.settings.ceremony_lifetime.as_seconds_f64(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Json(CeremonyStarted { ceremony, options }))
    }

    /// Take a ceremony's state back. It is deleted as it is read, so a ceremony finishes
    /// once.
    async fn close_ceremony<T: DeserializeOwned>(
        &self,
        ceremony: &str,
        kind: &str,
    ) -> Result<(Option<Uuid>, T)> {
        let digest = secret::digest(ceremony);
        let mut tx = self.inner.db.presenting(&digest).await?;
        let row = sqlx::query!(
            "DELETE FROM ceremonies WHERE ceremony_sha256 = $1 AND kind = $2 AND expires_at > now() \
             RETURNING user_id, state",
            digest,
            kind
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| Problem::invalid("accounts.ceremony_invalid", "Start again: this took too long."))?;
        tx.commit().await?;
        Ok((
            row.user_id,
            serde_json::from_value(row.state).map_err(Problem::internal)?,
        ))
    }
}

/// Begin signing in with a passkey. Nobody is named: the passkey says whose it is.
#[utoipa::path(
    post,
    path = "/passkeys/authentication/start",
    tag = "accounts",
    responses((status = 200, body = CeremonyStarted<Object>))
)]
pub(crate) async fn start_authentication(
    State(accounts): State<Accounts>,
    client: Client,
) -> Result<Json<CeremonyStarted<RequestChallengeResponse>>> {
    accounts.limit_sign_in(&client).await?;
    let (options, state) = accounts
        .inner
        .webauthn
        .start_discoverable_authentication()
        .map_err(Problem::internal)?;
    accounts
        .open_ceremony("authentication", None, &state, options)
        .await
}

/// Finish signing in with a passkey.
#[utoipa::path(
    post,
    path = "/passkeys/authentication/finish",
    tag = "accounts",
    request_body = AuthenticationFinish,
    responses((status = 200, body = SessionStarted, description = "Signed in. A browser is also given its cookie."))
)]
pub(crate) async fn finish_authentication(
    State(accounts): State<Accounts>,
    actor: Option<Actor>,
    client: Client,
    Body(body): Body<AuthenticationFinish>,
) -> Result<Response> {
    accounts.limit_sign_in(&client).await?;
    let webauthn = &accounts.inner.webauthn;
    let (_, state) = accounts
        .close_ceremony::<DiscoverableAuthentication>(&body.ceremony, "authentication")
        .await?;
    let (claimed, credential_id) = webauthn
        .identify_discoverable_authentication(&body.credential)
        .map_err(|_| refused())?;

    let mut tx = accounts
        .inner
        .db
        .presenting(&secret::digest_of(credential_id))
        .await?;
    let stored = sqlx::query!(
        "SELECT user_id, passkey FROM passkeys WHERE credential_id = $1",
        credential_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .filter(|stored| stored.user_id == claimed)
    .ok_or_else(refused)?;
    let mut passkey: Passkey = serde_json::from_value(stored.passkey).map_err(Problem::internal)?;
    let result = webauthn
        .finish_discoverable_authentication_v2(&body.credential, state, &passkey)
        .map_err(|_| refused())?;

    let user = UserId(stored.user_id);
    db::act(&mut tx, user, user.into()).await?;
    // The library says whether the credential's counter or backup state moved.
    passkey.update_credential(&result);
    sqlx::query!(
        "UPDATE passkeys SET passkey = $2, last_used_at = now() WHERE credential_id = $1",
        credential_id,
        serde_json::to_value(&passkey).map_err(Problem::internal)?
    )
    .execute(&mut *tx)
    .await?;
    let live = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT FROM users WHERE user_id = $1 AND deleted_at IS NULL) AS "live!""#,
        user.0
    )
    .fetch_one(&mut *tx)
    .await?;
    if !live {
        return Err(refused());
    }
    let signed_in = accounts
        .sign_in(
            &mut tx,
            user,
            actor.as_ref(),
            body.client,
            "passkey",
            &client,
        )
        .await?;
    tx.commit().await?;
    Ok(signed_in.into_response())
}

/// Ask the authenticator for its pseudo-random function (WebAuthn's `prf` extension), whose
/// output unwraps the user's keys on a device (ADR 0054). The library writes no `prf`, and it
/// accepts the answer the authenticator gives, so the request is added to its options here.
fn asking_for_prf(options: CreationChallengeResponse) -> Result<serde_json::Value> {
    let mut options = serde_json::to_value(options).map_err(Problem::internal)?;
    let public_key = options
        .get_mut("publicKey")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| Problem::internal("registration options have no publicKey"))?;
    public_key
        .entry("extensions")
        .or_insert_with(|| serde_json::json!({}))["prf"] = serde_json::json!({});
    Ok(options)
}

/// Begin adding a passkey to the signed-in account. The options ask for the authenticator's
/// pseudo-random function, which unlocks the user's private data on a device.
#[utoipa::path(
    post,
    path = "/passkeys/registration/start",
    tag = "accounts",
    responses((status = 200, body = CeremonyStarted<Object>))
)]
pub(crate) async fn start_registration(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<CeremonyStarted<serde_json::Value>>> {
    accounts.fresh(&actor)?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let email = sqlx::query_scalar!("SELECT email FROM users WHERE user_id = $1", actor.user.0)
        .fetch_one(&mut *tx)
        .await?
        .ok_or_else(Problem::unauthenticated)?;
    let held = sqlx::query_scalar!(
        "SELECT credential_id FROM passkeys WHERE user_id = $1",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let (options, state) = accounts
        .inner
        .webauthn
        .start_passkey_registration(actor.user.0, &email, &email, Some(held))
        .map_err(Problem::internal)?;
    accounts
        .open_ceremony(
            "registration",
            Some(actor.user),
            &state,
            asking_for_prf(options)?,
        )
        .await
}

/// Finish adding a passkey.
#[utoipa::path(
    post,
    path = "/passkeys/registration/finish",
    tag = "accounts",
    request_body = RegistrationFinish,
    responses((status = 201, body = PasskeyView))
)]
pub(crate) async fn finish_registration(
    State(accounts): State<Accounts>,
    actor: Actor,
    client: Client,
    Body(body): Body<RegistrationFinish>,
) -> Result<Response> {
    accounts.fresh(&actor)?;
    let name = shape::label("name", &body.name)?;
    let (user, state) = accounts
        .close_ceremony::<PasskeyRegistration>(&body.ceremony, "registration")
        .await?;
    if user != Some(actor.user.0) {
        return Err(Problem::forbidden());
    }
    let passkey = accounts
        .inner
        .webauthn
        .finish_passkey_registration(&body.credential, &state)
        .map_err(|_| {
            Problem::invalid(
                "accounts.passkey_unusable",
                "This passkey could not be added.",
            )
        })?;

    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let credential_id: &[u8] = passkey.cred_id().as_ref();
    let added = sqlx::query_as!(
        PasskeyRow,
        "INSERT INTO passkeys (credential_id, user_id, name, passkey) VALUES ($1, $2, $3, $4) \
         RETURNING credential_id, name, created_at, last_used_at",
        credential_id,
        actor.user.0,
        name,
        serde_json::to_value(&passkey).map_err(Problem::internal)?
    )
    .fetch_one(&mut *tx)
    .await;
    if added.as_ref().is_err_and(problem::is_unique_violation) {
        return Err(Problem::conflict(
            "accounts.passkey_exists",
            "This passkey is already on an account.",
        ));
    }
    let added = added?;
    events::record(
        &mut tx,
        actor.user,
        "passkey_added",
        Some(&client),
        serde_json::json!({ "name": name }),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(PasskeyView::from(added))).into_response())
}

struct PasskeyRow {
    credential_id: Vec<u8>,
    name: String,
    created_at: OffsetDateTime,
    last_used_at: Option<OffsetDateTime>,
}

impl From<PasskeyRow> for PasskeyView {
    fn from(row: PasskeyRow) -> Self {
        Self {
            credential_id: URL_SAFE_NO_PAD.encode(row.credential_id),
            name: row.name,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        }
    }
}

/// A credential's id as a path names it.
pub(crate) fn credential_id(text: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| Problem::not_found())
}

/// The account's passkeys.
#[utoipa::path(get, path = "/passkeys", tag = "accounts", responses((status = 200, body = [PasskeyView])))]
pub(crate) async fn list_passkeys(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<PasskeyView>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let rows = sqlx::query_as!(
        PasskeyRow,
        "SELECT credential_id, name, created_at, last_used_at FROM passkeys WHERE user_id = $1 ORDER BY created_at",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Remove a passkey, and the copy of the master key only it could unwrap.
#[utoipa::path(
    delete,
    path = "/passkeys/{credential_id}",
    tag = "accounts",
    params(("credential_id" = String, Path, description = "The credential's id, in base64url."), Key),
    responses((status = 204))
)]
pub(crate) async fn remove_passkey(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    InPath(id): InPath<String>,
) -> Result<Response> {
    accounts.fresh(&actor)?;
    let id = credential_id(&id)?;
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let removed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!("DELETE FROM passkey_wraps WHERE credential_id = $1", id)
                    .execute(&mut **tx)
                    .await?;
                let removed = sqlx::query!("DELETE FROM passkeys WHERE credential_id = $1", id)
                    .execute(&mut **tx)
                    .await?;
                if removed.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                let detail = serde_json::json!({});
                events::record(tx, user, "passkey_removed", Some(&client), detail).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(removed)
}
