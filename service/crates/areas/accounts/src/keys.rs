//! The server's side of the encryption of private data.
//!
//! A user's private rows are encrypted on their devices under keys the service never holds.
//! What is stored here is those keys wrapped by other keys: the master key under the
//! recovery key, under a passphrase, and under each passkey; each space's key under the
//! master key; and, while a new device waits to be let in, the master key sealed to that
//! device. The service checks that what it is given is text of a bounded size and nothing
//! else, because there is nothing else it can check: it cannot open any of it. Deleting an
//! account's rows here is what makes every copy of its private data unreadable.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, Client, InPath};
use riffle_service_kernel::{Actor, Problem, Result, Via, problem};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::passkeys::credential_id;
use crate::{Accounts, events, shape};

/// An account's keys as a device wraps them and the service stores them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct StoredAccountKeys {
    /// The master key's id, which travels with everything it wraps.
    pub key_id: String,
    /// The master key, wrapped by the recovery key.
    pub wrapped_by_recovery: String,
    /// The recovery key, wrapped by the master key, so a signed-in device can show it again.
    pub recovery_wrapped_by_master: String,
    /// The public half of the account's key pair, which is not secret.
    pub public_key: String,
    /// The master key wrapped by a key stretched from a passphrase, if the user set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_by_passphrase: Option<String>,
    /// How the passphrase was stretched. Present exactly when the wrap above is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub kdf_params: Option<Value>,
}

/// The master key wrapped by a key only one passkey can derive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PasskeyWrap {
    /// The id of the master key wrapped.
    pub key_id: String,
    /// The master key, wrapped by the key the passkey derives through the PRF extension.
    pub wrapped_by_prf: String,
}

/// Everything a device needs to unwrap the master key by one of the ways the user has.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AccountKeysView {
    /// The keys as the device stored them.
    #[serde(flatten)]
    pub keys: StoredAccountKeys,
    /// The passkey wraps, by the credential's id in base64url.
    pub passkey_wraps: std::collections::BTreeMap<String, PasskeyWrap>,
}

/// A space's key, wrapped by the master key.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewSpaceKey {
    /// The new key's id, which travels with every row it encrypts.
    pub key_id: String,
    /// The space key, wrapped by the account's master key.
    pub wrapped_by_master: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SpaceKeyView {
    /// The key's id, which travels with every row it encrypts.
    pub key_id: String,
    /// The space key, wrapped by the account's master key.
    pub wrapped_by_master: String,
    /// When the key was added.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Set when a newer key encrypts new writes.
    #[serde(with = "time::serde::rfc3339::option")]
    pub retired_at: Option<OffsetDateTime>,
}

/// A new device asking to be given the master key.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct DeviceApprovalRequest {
    /// The public half of a key pair the new device made, which the master key is sealed to.
    pub new_device_public_key: String,
}

/// The master key sealed to a new device's public key by a device that holds it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SealedMasterKey {
    /// The master key, sealed so that only the asking device can open it.
    pub sealed_master_key: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct DeviceApprovalView {
    /// The request, as the new device and the approving one name it.
    pub request_id: Uuid,
    /// The public key the new device asked with.
    pub new_device_public_key: String,
    /// Present once approved. Only the device that asked can open it.
    pub sealed_master_key: Option<String>,
    /// `pending`, `approved`, `refused`, or `expired`.
    pub state: String,
    /// When the new device asked.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the request stops waiting for an answer.
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// The account's wrapped keys.
#[utoipa::path(get, path = "/keys", tag = "accounts", responses((status = 200, body = AccountKeysView)))]
pub(crate) async fn read_keys(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<AccountKeysView>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let keys = sqlx::query_as!(
        StoredAccountKeys,
        "SELECT key_id, wrapped_by_recovery, recovery_wrapped_by_master, public_key, wrapped_by_passphrase, \
                kdf_params FROM account_keys WHERE user_id = $1",
        actor.user.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    let wraps = sqlx::query!(
        "SELECT credential_id, key_id, wrapped_by_prf FROM passkey_wraps WHERE user_id = $1",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    let passkey_wraps = wraps
        .into_iter()
        .map(|wrap| {
            let id = URL_SAFE_NO_PAD.encode(wrap.credential_id);
            (
                id,
                PasskeyWrap {
                    key_id: wrap.key_id,
                    wrapped_by_prf: wrap.wrapped_by_prf,
                },
            )
        })
        .collect();
    Ok(Json(AccountKeysView {
        keys,
        passkey_wraps,
    }))
}

/// Store the account's wrapped keys. A device does this once, when the account is new;
/// replacing them later needs a fresh sign-in.
#[utoipa::path(
    put,
    path = "/keys",
    tag = "accounts",
    params(Key),
    request_body = StoredAccountKeys,
    responses((status = 204))
)]
pub(crate) async fn store_keys(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    Body(body): Body<StoredAccountKeys>,
) -> Result<Response> {
    shape::label("key_id", &body.key_id)?;
    shape::sealed("wrapped_by_recovery", &body.wrapped_by_recovery)?;
    shape::sealed(
        "recovery_wrapped_by_master",
        &body.recovery_wrapped_by_master,
    )?;
    shape::sealed("public_key", &body.public_key)?;
    match (&body.wrapped_by_passphrase, &body.kdf_params) {
        (Some(wrapped), Some(Value::Object(_))) => shape::sealed("wrapped_by_passphrase", wrapped)?,
        (None, None) => {}
        _ => return Err(Problem::field_malformed("kdf_params")),
    }

    // A replacement needs a fresh sign-in, which is known only once the transaction shows
    // keys are already held.
    let fresh = accounts.fresh(&actor);
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let stored = once(&mut tx, &actor, &key, body, StatusCode::NO_CONTENT, move |tx, body| {
        Box::pin(async move {
            let held = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT FROM account_keys WHERE user_id = $1) AS "held!""#,
                user.0
            )
            .fetch_one(&mut **tx)
            .await?;
            if held {
                fresh?;
            }
            sqlx::query!(
                "INSERT INTO account_keys (user_id, key_id, wrapped_by_recovery, recovery_wrapped_by_master, \
                     public_key, wrapped_by_passphrase, kdf_params) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7) \
                 ON CONFLICT (user_id) DO UPDATE SET key_id = EXCLUDED.key_id, \
                     wrapped_by_recovery = EXCLUDED.wrapped_by_recovery, \
                     recovery_wrapped_by_master = EXCLUDED.recovery_wrapped_by_master, \
                     public_key = EXCLUDED.public_key, wrapped_by_passphrase = EXCLUDED.wrapped_by_passphrase, \
                     kdf_params = EXCLUDED.kdf_params",
                user.0,
                body.key_id,
                body.wrapped_by_recovery,
                body.recovery_wrapped_by_master,
                body.public_key,
                body.wrapped_by_passphrase,
                body.kdf_params
            )
            .execute(&mut **tx)
            .await?;
            let kind = if held { "keys_replaced" } else { "keys_stored" };
            let detail = serde_json::json!({ "key_id": body.key_id });
            events::record(tx, user, kind, Some(&client), detail).await
        })
    })
    .await?;
    tx.commit().await?;
    Ok(stored)
}

/// Store the master key as one of the user's passkeys wraps it.
#[utoipa::path(
    put,
    path = "/keys/passkeys/{credential_id}",
    tag = "accounts",
    params(("credential_id" = String, Path, description = "The credential's id, in base64url."), Key),
    request_body = PasskeyWrap,
    responses((status = 204))
)]
pub(crate) async fn store_passkey_wrap(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    InPath(id): InPath<String>,
    Body(body): Body<PasskeyWrap>,
) -> Result<Response> {
    shape::label("key_id", &body.key_id)?;
    shape::sealed("wrapped_by_prf", &body.wrapped_by_prf)?;
    let id = credential_id(&id)?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let stored = once(
        &mut tx,
        &actor,
        &key,
        body,
        StatusCode::NO_CONTENT,
        move |tx, body| {
            Box::pin(async move {
                // Only for a passkey that is the user's: row-level security hides every other.
                let stored = sqlx::query!(
                    "INSERT INTO passkey_wraps (credential_id, user_id, key_id, wrapped_by_prf) \
                 SELECT credential_id, user_id, $2, $3 FROM passkeys WHERE credential_id = $1 \
                 ON CONFLICT (credential_id) DO UPDATE SET key_id = EXCLUDED.key_id, \
                     wrapped_by_prf = EXCLUDED.wrapped_by_prf",
                    id,
                    body.key_id,
                    body.wrapped_by_prf
                )
                .execute(&mut **tx)
                .await?;
                if stored.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(stored)
}

fn own_space(actor: &Actor, space_id: Uuid) -> Result<()> {
    if actor.space.0 == space_id {
        Ok(())
    } else {
        Err(Problem::not_found())
    }
}

/// A space's keys, the one in force and those it replaced.
#[utoipa::path(
    get,
    path = "/spaces/{space_id}/keys",
    tag = "accounts",
    params(("space_id" = Uuid, Path, description = "The space.")),
    responses((status = 200, body = [SpaceKeyView]))
)]
pub(crate) async fn list_space_keys(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(space_id): InPath<Uuid>,
) -> Result<Json<Vec<SpaceKeyView>>> {
    own_space(&actor, space_id)?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let keys = sqlx::query_as!(
        SpaceKeyView,
        "SELECT key_id, wrapped_by_master, created_at, retired_at FROM space_keys \
         WHERE space_id = $1 ORDER BY created_at",
        space_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(keys))
}

/// Give a space a new key. The key it had is retired: it still opens what it encrypted, and
/// new writes use the new one.
#[utoipa::path(
    post,
    path = "/spaces/{space_id}/keys",
    tag = "accounts",
    params(("space_id" = Uuid, Path, description = "The space."), Key),
    request_body = NewSpaceKey,
    responses((status = 201, body = SpaceKeyView))
)]
pub(crate) async fn add_space_key(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    InPath(space_id): InPath<Uuid>,
    Body(body): Body<NewSpaceKey>,
) -> Result<Response> {
    own_space(&actor, space_id)?;
    shape::label("key_id", &body.key_id)?;
    shape::sealed("wrapped_by_master", &body.wrapped_by_master)?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let added = once(&mut tx, &actor, &key, body, StatusCode::CREATED, move |tx, body| {
        Box::pin(async move {
            sqlx::query!(
                "UPDATE space_keys SET retired_at = now() WHERE space_id = $1 AND retired_at IS NULL",
                space_id
            )
            .execute(&mut **tx)
            .await?;
            let added = sqlx::query_as!(
                SpaceKeyView,
                "INSERT INTO space_keys (space_id, key_id, wrapped_by_master) VALUES ($1, $2, $3) \
                 RETURNING key_id, wrapped_by_master, created_at, retired_at",
                space_id,
                body.key_id,
                body.wrapped_by_master
            )
            .fetch_one(&mut **tx)
            .await;
            if added.as_ref().is_err_and(problem::is_unique_violation) {
                return Err(Problem::conflict(
                    "accounts.key_exists",
                    "This space already has a key with this id.",
                ));
            }
            Ok(added?)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(added)
}

impl DeviceApprovalView {
    /// A request nobody answered in time reads as expired from then on.
    fn seen_now(mut self) -> Self {
        if self.state == "pending" && self.expires_at < OffsetDateTime::now_utc() {
            self.state = "expired".to_owned();
        }
        self
    }
}

/// The requests from new devices that are waiting for an answer.
#[utoipa::path(
    get,
    path = "/device-approvals",
    tag = "accounts",
    responses((status = 200, body = [DeviceApprovalView]))
)]
pub(crate) async fn list_device_approvals(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<DeviceApprovalView>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let waiting = sqlx::query_as!(
        DeviceApprovalView,
        "SELECT request_id, new_device_public_key, sealed_master_key, state, created_at, expires_at \
         FROM device_approvals WHERE user_id = $1 AND state = 'pending' AND expires_at > now() \
         ORDER BY request_id",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(waiting))
}

/// Ask, from a new device, to be given the master key by a device that has it.
#[utoipa::path(
    post,
    path = "/device-approvals",
    tag = "accounts",
    params(Key),
    request_body = DeviceApprovalRequest,
    responses((status = 201, body = DeviceApprovalView))
)]
pub(crate) async fn request_device_approval(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    Body(body): Body<DeviceApprovalRequest>,
) -> Result<Response> {
    shape::sealed("new_device_public_key", &body.new_device_public_key)?;
    let user = actor.user;
    let lifetime = accounts.inner.settings.approval_lifetime.as_seconds_f64();
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let made = once(&mut tx, &actor, &key, body, StatusCode::CREATED, move |tx, body| {
        Box::pin(async move {
            let made = sqlx::query_as!(
                DeviceApprovalView,
                "INSERT INTO device_approvals (request_id, user_id, new_device_public_key, expires_at) \
                 VALUES ($1, $2, $3, now() + make_interval(secs => $4)) \
                 RETURNING request_id, new_device_public_key, sealed_master_key, state, created_at, expires_at",
                Uuid::now_v7(),
                user.0,
                body.new_device_public_key,
                lifetime
            )
            .fetch_one(&mut **tx)
            .await?;
            let detail = serde_json::json!({});
            events::record(tx, user, "device_asked", Some(&client), detail).await?;
            Ok(made)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(made)
}

/// One request, which the new device reads until it is answered.
#[utoipa::path(
    get,
    path = "/device-approvals/{request_id}",
    tag = "accounts",
    params(("request_id" = Uuid, Path, description = "The request.")),
    responses((status = 200, body = DeviceApprovalView))
)]
pub(crate) async fn read_device_approval(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(request_id): InPath<Uuid>,
) -> Result<Json<DeviceApprovalView>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let found = sqlx::query_as!(
        DeviceApprovalView,
        "SELECT request_id, new_device_public_key, sealed_master_key, state, created_at, expires_at \
         FROM device_approvals WHERE request_id = $1",
        request_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    Ok(Json(found.seen_now()))
}

/// Answer a request that is still waiting: with the sealed key to approve it, or with
/// nothing to refuse it.
async fn answer(
    accounts: &Accounts,
    actor: &Actor,
    key: &Key,
    client: Client,
    request_id: Uuid,
    sealed: Option<String>,
) -> Result<Response> {
    let session = match actor.via {
        Via::Session { session_id, .. } => session_id,
        Via::Token { .. } => return Err(Problem::forbidden()),
    };
    let user = actor.user;
    let mut tx = accounts.inner.db.acting_as(actor).await?;
    let answered = once(&mut tx, actor, key, sealed, StatusCode::OK, move |tx, sealed| {
        Box::pin(async move {
            let answered = sqlx::query_as!(
                DeviceApprovalView,
                "UPDATE device_approvals SET sealed_master_key = $2, approved_by_session = $3, \
                     state = CASE WHEN $2::text IS NULL THEN 'refused' ELSE 'approved' END \
                 WHERE request_id = $1 AND state = 'pending' AND expires_at > now() \
                 RETURNING request_id, new_device_public_key, sealed_master_key, state, created_at, expires_at",
                request_id,
                sealed,
                session
            )
            .fetch_optional(&mut **tx)
            .await?
            .ok_or_else(Problem::not_found)?;
            let kind = format!("device_{}", answered.state);
            events::record(tx, user, &kind, Some(&client), serde_json::json!({})).await?;
            Ok(answered)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(answered)
}

/// Let a new device in, from a device that holds the master key.
#[utoipa::path(
    post,
    path = "/device-approvals/{request_id}/approve",
    tag = "accounts",
    params(("request_id" = Uuid, Path, description = "The request."), Key),
    request_body = SealedMasterKey,
    responses((status = 200, body = DeviceApprovalView))
)]
pub(crate) async fn approve_device(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    InPath(request_id): InPath<Uuid>,
    Body(body): Body<SealedMasterKey>,
) -> Result<Response> {
    accounts.fresh(&actor)?;
    shape::sealed("sealed_master_key", &body.sealed_master_key)?;
    let sealed = Some(body.sealed_master_key);
    answer(&accounts, &actor, &key, client, request_id, sealed).await
}

/// Refuse a new device's request.
#[utoipa::path(
    post,
    path = "/device-approvals/{request_id}/refuse",
    tag = "accounts",
    params(("request_id" = Uuid, Path, description = "The request."), Key),
    responses((status = 200, body = DeviceApprovalView))
)]
pub(crate) async fn refuse_device(
    State(accounts): State<Accounts>,
    actor: Actor,
    key: Key,
    client: Client,
    InPath(request_id): InPath<Uuid>,
) -> Result<Response> {
    answer(&accounts, &actor, &key, client, request_id, None).await
}
