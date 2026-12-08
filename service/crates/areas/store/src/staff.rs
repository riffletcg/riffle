//! The accounts its owner names to run a store beside them, and the store's keys each of them
//! holds.
//!
//! A store's business space is encrypted like any other space, under a key its owner's
//! devices make. Each member of staff holds that key sealed to their own account's key pair,
//! never a key shared between them, so taking one member off deletes their copies alone. Their
//! leaving marks the key due to be replaced: the owner's device makes a new space key and seals
//! it for each member who stays, which clears the mark.

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_changes::Members;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, UserId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Role, Store, owning, role};

/// One account on a store's staff.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StaffMember {
    pub user_id: UserId,
    #[serde(with = "time::serde::rfc3339")]
    pub added_at: OffsetDateTime,
    /// The public half of the member's key pair, which the owner's device seals the store's
    /// key to; none until the member's device has made their keys.
    pub public_key: Option<String>,
    /// The store's keys the member holds a sealed copy of.
    pub key_ids: Vec<String>,
}

/// One member's sealed copy of one of the store's keys.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StaffKey {
    pub user_id: UserId,
    /// The space key's id, as the owner's device gave it to the accounts area.
    pub key_id: String,
    /// The space key, sealed to the member's public key.
    pub sealed: String,
}

/// The store's keys as the reader holds them: every member's copies for its owner, a member's
/// own copies for them.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StoreKeys {
    /// Whether a member has left since the key in force was sealed, so the owner's device
    /// should make a new space key and seal it for each member who stays.
    pub rekey_due: bool,
    pub keys: Vec<StaffKey>,
}

/// A store's key, sealed by the owner's device for each member of its staff.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SealedKey {
    /// The space key's id.
    pub key_id: String,
    /// One sealed copy for each member of the staff, and for no one else.
    pub members: Vec<MemberCopy>,
}

/// One member's copy of a key being sealed for the staff.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MemberCopy {
    pub user_id: UserId,
    /// The space key, sealed to the member's public key.
    pub sealed: String,
}

/// The most characters of a key's id, and of a sealed copy.
const KEY_ID_MOST: usize = 200;
const SEALED_MOST: usize = 4096;

/// A store's staff, as its owner sees them, with each member's public key and the store's keys
/// they hold.
#[utoipa::path(get, path = "/stores/{store_id}/staff", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store.")),
    responses((status = 200, body = [StaffMember])))]
pub(crate) async fn list_staff(
    State(area): State<Store>,
    actor: Actor,
    InPath(store): InPath<Uuid>,
) -> Result<Json<Vec<StaffMember>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    owning(&mut tx, actor.user, store).await?;
    let found = sqlx::query!(
        r#"SELECT m.user_id, m.added_at,
                  array_remove(array_agg(k.key_id ORDER BY k.created_at), NULL) AS "key_ids!"
           FROM staff m LEFT JOIN staff_keys k USING (store_id, user_id)
           WHERE m.store_id = $1 GROUP BY m.user_id, m.added_at ORDER BY m.added_at"#,
        store
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut staff = Vec::with_capacity(found.len());
    for member in found {
        let user_id = UserId(member.user_id);
        staff.push(StaffMember {
            user_id,
            added_at: member.added_at,
            public_key: area.inner.accounts.public_key(user_id).await?,
            key_ids: member.key_ids,
        });
    }
    Ok(Json(staff))
}

/// Name an account to a store's staff. Only its owner does.
#[utoipa::path(put, path = "/stores/{store_id}/staff/{user_id}", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."),
           ("user_id" = UserId, Path, description = "The account."), Key),
    responses((status = 204)))]
pub(crate) async fn add_staff(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath((store, user)): InPath<(Uuid, UserId)>,
) -> Result<Response> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let me = actor.user;
    let added = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                owning(tx, me, store).await?;
                let account = area.inner.accounts.account(user).await?;
                if user == me || !account.is_some_and(|account| account.deleted_at.is_none()) {
                    return Err(Problem::not_found());
                }
                sqlx::query!(
                    "INSERT INTO staff (store_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    store,
                    user.0
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(added)
}

/// Take an account off a store's staff: its owner takes anyone off, and a member of staff
/// takes themself off. Their copies of the store's keys go with them, and the store's key is
/// due to be replaced.
#[utoipa::path(delete, path = "/stores/{store_id}/staff/{user_id}", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."),
           ("user_id" = UserId, Path, description = "The account."), Key),
    responses((status = 204)))]
pub(crate) async fn remove_staff(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath((store, user)): InPath<(Uuid, UserId)>,
) -> Result<Response> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let me = actor.user;
    let removed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                if role(tx, me, store).await? == Role::Staff && user != me {
                    return Err(Problem::forbidden());
                }
                // Marked first: a member who leaves runs the store no longer once their place
                // is gone.
                sqlx::query!(
                    "UPDATE stores SET rekey_due = true WHERE store_id = $1",
                    store
                )
                .execute(&mut **tx)
                .await?;
                let removed = sqlx::query!(
                    "DELETE FROM staff WHERE store_id = $1 AND user_id = $2",
                    store,
                    user.0
                )
                .execute(&mut **tx)
                .await?;
                if removed.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(removed)
}

/// The store's keys as the reader holds them: its owner reads every member's copies and
/// whether the key is due to be replaced; a member of staff reads their own copies.
#[utoipa::path(get, path = "/stores/{store_id}/keys", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store.")),
    responses((status = 200, body = StoreKeys)))]
pub(crate) async fn read_keys(
    State(area): State<Store>,
    actor: Actor,
    InPath(store): InPath<Uuid>,
) -> Result<Json<StoreKeys>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    role(&mut tx, actor.user, store).await?;
    let rekey_due = sqlx::query_scalar!("SELECT rekey_due FROM stores WHERE store_id = $1", store)
        .fetch_one(&mut *tx)
        .await?;
    let keys = sqlx::query_as!(
        StaffKey,
        r#"SELECT user_id AS "user_id: UserId", key_id, sealed FROM staff_keys
           WHERE store_id = $1 ORDER BY created_at, user_id"#,
        store
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(StoreKeys { rekey_due, keys }))
}

/// Give each member of a store's staff their sealed copy of one of the store's keys. Only its
/// owner does, for every member at once, which clears the mark that the key is due to be
/// replaced. A copy for someone not on the staff, or none for someone who is, is refused.
#[utoipa::path(put, path = "/stores/{store_id}/keys", tag = "store",
    params(("store_id" = Uuid, Path, description = "The store."), Key),
    request_body = SealedKey,
    responses((status = 204)))]
pub(crate) async fn seal_key(
    State(area): State<Store>,
    actor: Actor,
    key: Key,
    InPath(store): InPath<Uuid>,
    Body(body): Body<SealedKey>,
) -> Result<Response> {
    bounded("key_id", &body.key_id, KEY_ID_MOST)?;
    for copy in &body.members {
        bounded("sealed", &copy.sealed, SEALED_MOST)?;
    }
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let me = actor.user;
    let sealed = once(
        &mut tx,
        &actor,
        &key,
        body,
        StatusCode::NO_CONTENT,
        move |tx, body| {
            Box::pin(async move {
                owning(tx, me, store).await?;
                let mut staff = sqlx::query_scalar!(
                    "SELECT user_id FROM staff WHERE store_id = $1 ORDER BY user_id",
                    store
                )
                .fetch_all(&mut **tx)
                .await?;
                staff.sort_unstable();
                let mut named: Vec<Uuid> = body.members.iter().map(|copy| copy.user_id.0).collect();
                named.sort_unstable();
                if named != staff {
                    return Err(Problem::invalid(
                        "store.key_copies_mismatched",
                        "Seal one copy of the key for each member of the staff, and no one else.",
                    ));
                }
                for copy in &body.members {
                    sqlx::query!(
                        "INSERT INTO staff_keys (store_id, user_id, key_id, sealed) VALUES ($1, $2, $3, $4) \
                         ON CONFLICT (store_id, user_id, key_id) DO UPDATE SET sealed = EXCLUDED.sealed",
                        store,
                        copy.user_id.0,
                        body.key_id.trim(),
                        copy.sealed.trim()
                    )
                    .execute(&mut **tx)
                    .await?;
                }
                sqlx::query!(
                    "UPDATE stores SET rekey_due = false WHERE store_id = $1",
                    store
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(sealed)
}

/// Lets a store's staff sync its business space, as its owner's devices do. Only a space its
/// owner made a business space lets anyone else in.
#[async_trait]
impl Members for Store {
    async fn member(&self, user: UserId, space: SpaceId) -> Result<bool> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let staffed = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM staff WHERE store_id = $1 AND user_id = $2) AS "staffed!""#,
            space.0,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(staffed && self.inner.accounts.business_space(space).await?)
    }
}
