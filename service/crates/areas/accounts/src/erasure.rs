//! The two requests that reach every area: a copy of everything, and the end of everything.
//!
//! Erasure runs as a role of its own, in one transaction across every area's schema, so an
//! account is erased whole or not at all. What it leaves is the least that keeps other
//! people's data whole: the account's id with a date of deletion and no address, so that
//! what others hold can say "deleted user"; and one line, the id and the date, in a log kept
//! outside the database. A database restored from a backup taken before an erasure has the
//! erased rows again; applying the log to it erases them again.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::TryStreamExt;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use riffle_service_kernel::request::{Body, Client};
use riffle_service_kernel::{Actor, Problem, Result, UserData, UserId, db};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;

use crate::sessions::{SESSION_COOKIE, set_cookie};
use crate::{AREA, Accounts, events};

/// The log of erasures, one small object per account, in a store that is not the database.
pub struct ErasureLog {
    store: Arc<dyn ObjectStore>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    user_id: UserId,
    #[serde(with = "time::serde::rfc3339")]
    erased_at: OffsetDateTime,
}

impl ErasureLog {
    /// A log kept in a store.
    pub fn new(store: Arc<dyn ObjectStore>) -> Self {
        Self { store }
    }

    async fn append(&self, entry: &Entry) -> Result<()> {
        let path = Path::from(format!("{}.json", entry.user_id));
        let line = serde_json::to_vec(entry).map_err(Problem::internal)?;
        self.store
            .put(&path, line.into())
            .await
            .map_err(Problem::internal)?;
        Ok(())
    }

    async fn entries(&self) -> Result<Vec<Entry>> {
        let listed: Vec<_> = self
            .store
            .list(None)
            .try_collect()
            .await
            .map_err(Problem::internal)?;
        let mut entries = Vec::with_capacity(listed.len());
        for object in listed {
            let found = self
                .store
                .get(&object.location)
                .await
                .map_err(Problem::internal)?;
            let bytes = found.bytes().await.map_err(Problem::internal)?;
            entries.push(serde_json::from_slice(&bytes).map_err(Problem::internal)?);
        }
        Ok(entries)
    }
}

/// Everything the service holds about an account, by area.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Export {
    /// Always `riffle.account-export`.
    pub format: String,
    /// The format's version, [`EXPORT_VERSION`].
    pub version: u32,
    /// When the copy was made.
    #[serde(with = "time::serde::rfc3339")]
    pub exported_at: OffsetDateTime,
    /// The account copied.
    pub user_id: UserId,
    /// What each area holds, under the area's name.
    #[schema(value_type = Object)]
    pub areas: BTreeMap<String, Value>,
}

/// The format's version: it rises when a field is removed or changes meaning.
pub const EXPORT_VERSION: u32 = 1;

/// A request to erase the account, which names its address so it is not sent by accident.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ErasureRequest {
    /// The account's address, typed by the user.
    pub email: String,
}

impl Accounts {
    fn user_data(&self) -> Result<Vec<Arc<dyn UserData>>> {
        let wired = self.inner.user_data.get();
        if wired.is_empty() {
            Err(Problem::internal("the areas' user data was never wired"))
        } else {
            Ok(wired)
        }
    }

    /// Everything every area holds about a user.
    pub async fn export_account(&self, user: UserId) -> Result<Export> {
        let mut areas = BTreeMap::new();
        for area in self.user_data()? {
            areas.insert(area.area().to_owned(), area.export(user).await?);
        }
        Ok(Export {
            format: "riffle.account-export".to_owned(),
            version: EXPORT_VERSION,
            exported_at: OffsetDateTime::now_utc(),
            user_id: user,
            areas,
        })
    }

    /// Erase an account in every area, in one transaction: all of it goes, or none does.
    pub async fn erase_account(&self, user: UserId) -> Result<()> {
        self.erase(user, None).await
    }

    async fn erase(&self, user: UserId, logged_at: Option<OffsetDateTime>) -> Result<()> {
        let mut tx = self.inner.erasure.acting(user, user.into()).await?;
        for area in self.user_data()? {
            db::enter(&mut tx, area.area()).await?;
            area.erase(&mut tx, user).await?;
        }
        db::enter(&mut tx, AREA).await?;
        sqlx::query(
            "INSERT INTO erasures (user_id, erased_at) VALUES ($1, coalesce($2, now())) \
             ON CONFLICT (user_id) DO NOTHING",
        )
        .bind(user.0)
        .bind(logged_at)
        .execute(&mut *tx)
        .await?;
        let erased_at = sqlx::query_scalar("SELECT erased_at FROM erasures WHERE user_id = $1")
            .bind(user.0)
            .fetch_one(&mut *tx)
            .await?;
        // The line outside the database is written before the erasure is committed: a line
        // for an erasure that then failed is applied again harmlessly, and an erasure with
        // no line would be undone by the next restore.
        self.inner
            .erasure_log
            .append(&Entry {
                user_id: user,
                erased_at,
            })
            .await?;
        tx.commit().await?;
        tracing::info!(target: "riffle::erasure", user_id = %user, "an account was erased");
        Ok(())
    }

    /// Erase again every account the log names and the database does not, which is what a
    /// restore from a backup needs. Returns how many it erased.
    pub async fn reapply_erasures(&self) -> Result<usize> {
        let mut reapplied = 0;
        for entry in self.inner.erasure_log.entries().await? {
            let recorded: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT FROM erasures WHERE user_id = $1)")
                    .bind(entry.user_id.0)
                    .fetch_one(self.inner.db.pool())
                    .await?;
            if !recorded {
                self.erase(entry.user_id, Some(entry.erased_at)).await?;
                reapplied += 1;
            }
        }
        Ok(reapplied)
    }
}

/// The tables whose rows carry the account's id and go with it.
const OWN_TABLES: &[&str] = &[
    "passkey_wraps",
    "account_keys",
    "device_approvals",
    "passkeys",
    "retired_refresh_tokens",
    "sessions",
    "authorization_codes",
    "grants",
    "tokens",
    "consents",
    "ceremonies",
    "access_log",
    "security_events",
    "handle_claims",
    "idempotency_keys",
    "outbox",
];

#[async_trait]
impl UserData for Accounts {
    fn area(&self) -> &'static str {
        AREA
    }

    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'account', (SELECT jsonb_build_object('email', email, 'created_at', created_at,
                        'trust_level', trust_level, 'supporter', supporter)
                    FROM users WHERE user_id = $1),
                'space', (SELECT to_jsonb(s) - 'owner_id' FROM spaces s WHERE owner_id = $1),
                'passkeys', (SELECT coalesce(jsonb_agg(jsonb_build_object('name', name,
                        'created_at', created_at, 'last_used_at', last_used_at)), '[]')
                    FROM passkeys WHERE user_id = $1),
                'sessions', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'method', method,
                        'user_agent', user_agent, 'ip_prefix', ip_prefix, 'created_at', created_at,
                        'last_seen_at', last_seen_at)), '[]')
                    FROM sessions WHERE user_id = $1),
                'tokens', (SELECT coalesce(jsonb_agg(jsonb_build_object('name', name, 'scopes', scopes,
                        'created_at', created_at, 'expires_at', expires_at, 'revoked_at', revoked_at)), '[]')
                    FROM tokens WHERE user_id = $1),
                'grants', (SELECT coalesce(jsonb_agg(jsonb_build_object('client_id', g.client_id,
                        'client_name', c.name, 'resource', g.resource, 'scopes', g.scopes,
                        'created_at', g.created_at, 'revoked_at', g.revoked_at)), '[]')
                    FROM grants g JOIN clients c USING (client_id) WHERE g.user_id = $1),
                'consents', (SELECT coalesce(jsonb_agg(jsonb_build_object('purpose', purpose,
                        'text_version', text_version, 'granted_at', granted_at, 'revoked_at', revoked_at)), '[]')
                    FROM consents WHERE user_id = $1),
                'security_events', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'at', at,
                        'ip_prefix', ip_prefix, 'detail', detail)), '[]')
                    FROM security_events WHERE user_id = $1),
                'access_log', (SELECT coalesce(jsonb_agg(jsonb_build_object('actor', actor,
                        'action', action, 'at', at)), '[]')
                    FROM access_log WHERE user_id = $1),
                'handle_claims', (SELECT coalesce(jsonb_agg(to_jsonb(h) - 'user_id' ORDER BY claimed_at), '[]')
                    FROM handle_claims h WHERE user_id = $1),
                'keys', (SELECT to_jsonb(k) - 'user_id' FROM account_keys k WHERE user_id = $1),
                'space_keys', (SELECT coalesce(jsonb_agg(to_jsonb(k) - 'space_id'), '[]')
                    FROM space_keys k WHERE space_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        // Links are found by the account's address, so they go before the address does.
        sqlx::query("DELETE FROM email_links")
            .execute(&mut *erasure)
            .await?;
        db::delete_owned(erasure, OWN_TABLES, user).await?;
        // The keys go here: from this statement on, no copy of the account's private data
        // can be opened by anyone.
        sqlx::query("DELETE FROM space_keys WHERE space_id = $1")
            .bind(user.0)
            .execute(&mut *erasure)
            .await?;
        sqlx::query("DELETE FROM spaces WHERE owner_id = $1")
            .bind(user.0)
            .execute(&mut *erasure)
            .await?;
        sqlx::query(
            "UPDATE users SET email = NULL, deleted_at = coalesce(deleted_at, now()), staff = false, \
                 closed_at = NULL, closed_reason = NULL, erase_after = NULL, \
                 supporter = false, trust_level = 0 \
             WHERE user_id = $1",
        )
        .bind(user.0)
        .execute(&mut *erasure)
        .await?;
        Ok(())
    }
}

/// A copy of everything the service holds about the account.
#[utoipa::path(post, path = "/export", tag = "accounts", responses((status = 200, body = Export)))]
pub(crate) async fn export(
    State(accounts): State<Accounts>,
    actor: Actor,
    client: Client,
) -> Result<Json<Export>> {
    accounts.fresh(&actor)?;
    let export = accounts.export_account(actor.user).await?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    events::record(
        &mut tx,
        actor.user,
        "exported",
        Some(&client),
        serde_json::json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(export))
}

/// Erase the account and everything every area holds for it. This cannot be undone.
#[utoipa::path(
    post,
    path = "/erasure",
    tag = "accounts",
    request_body = ErasureRequest,
    responses((status = 204, description = "The account is gone."))
)]
pub(crate) async fn erase(
    State(accounts): State<Accounts>,
    actor: Actor,
    Body(body): Body<ErasureRequest>,
) -> Result<Response> {
    accounts.fresh(&actor)?;
    let email = accounts.email(actor.user).await?;
    if email.as_deref() != Some(body.email.trim().to_lowercase().as_str()) {
        return Err(Problem::invalid(
            "accounts.erasure_unconfirmed",
            "Type the account's address to erase it.",
        ));
    }
    accounts.erase_account(actor.user).await?;
    let cleared = [(
        header::SET_COOKIE,
        set_cookie(SESSION_COOKIE, "", Duration::ZERO),
    )];
    Ok((StatusCode::NO_CONTENT, cleared).into_response())
}
