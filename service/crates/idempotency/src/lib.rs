//! Writes that are safe to send twice.
//!
//! A client that does not know whether a write arrived sends it again with the same
//! `Idempotency-Key`. The first result of each key is stored in the transaction of the write
//! itself, so the write and its record commit or fail together, and a second request with the
//! key gets the stored result and changes nothing.

#![forbid(unsafe_code)]

use axum::Json;
use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::{Actor, Database, Problem, Tx, db, request, secret};
use serde::Serialize;
use serde_json::Value;

/// The SQL that defines `kernel.install_idempotency()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// The header a client names a write with.
pub const HEADER: &str = "idempotency-key";

/// The key a request carries, if any, and the request it was sent on.
#[derive(Clone, Debug)]
pub struct Key {
    value: Option<String>,
    route: String,
}

impl<S: Send + Sync> FromRequestParts<S> for Key {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Problem> {
        let value = request::text(&parts.headers, HEADER).map(str::to_owned);
        if value
            .as_ref()
            .is_some_and(|value| value.is_empty() || value.len() > 255)
        {
            return Err(Problem::invalid(
                "request.idempotency_key_invalid",
                "An idempotency key is 1 to 255 characters.",
            ));
        }
        Ok(Self {
            value,
            route: format!("{} {}", parts.method, parts.uri.path()),
        })
    }
}

/// Do a write once for its key.
///
/// With no key the work simply runs. With one, the first request runs the work and its
/// result is stored; a later request with the same key and the same body gets that result
/// again; and the same key on a different request is refused. Two requests that arrive
/// together cannot both run: the second waits for the first to commit.
pub async fn once<T, F>(
    tx: &mut Tx,
    actor: &Actor,
    key: &Key,
    body: &impl Serialize,
    status: StatusCode,
    work: F,
) -> Result<Response, Problem>
where
    T: Serialize,
    F: AsyncFnOnce(&mut Tx) -> Result<T, Problem>,
{
    let Some(value) = &key.value else {
        return Ok((status, Json(work(tx).await?)).into_response());
    };
    let body = serde_json::to_string(body).expect("a request body is plain data");
    let fingerprint = secret::digest(&format!("{} {body}", key.route));

    let claimed = sqlx::query(
        "INSERT INTO idempotency_keys (user_id, key, fingerprint) VALUES ($1, $2, $3) \
         ON CONFLICT DO NOTHING",
    )
    .bind(actor.user)
    .bind(value)
    .bind(&fingerprint)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        == 1;

    if claimed {
        let result = serde_json::to_value(work(tx).await?).expect("a result is plain data");
        sqlx::query(
            "UPDATE idempotency_keys SET status = $3, body = $4 WHERE user_id = $1 AND key = $2",
        )
        .bind(actor.user)
        .bind(value)
        .bind(status.as_u16() as i16)
        .bind(&result)
        .execute(&mut **tx)
        .await?;
        return Ok((status, Json(result)).into_response());
    }

    let (stored_fingerprint, stored_status, stored_body): (String, Option<i16>, Option<Value>) =
        sqlx::query_as("SELECT fingerprint, status, body FROM idempotency_keys WHERE user_id = $1 AND key = $2")
            .bind(actor.user)
            .bind(value)
            .fetch_one(&mut **tx)
            .await?;
    if stored_fingerprint != fingerprint {
        return Err(Problem::invalid(
            "request.idempotency_key_reused",
            "This idempotency key was used for a different request.",
        ));
    }
    let status = stored_status
        .and_then(|status| StatusCode::from_u16(status as u16).ok())
        .unwrap_or(status);
    Ok((status, Json(stored_body.unwrap_or(Value::Null))).into_response())
}

/// Delete the keys of one area that are more than a day old. The database is the relay
/// role's, the only one that may see an expired key that is not its own.
pub async fn sweep(relay: &Database, area: &str) -> sqlx::Result<u64> {
    let mut tx = relay.begin().await?;
    db::enter(&mut tx, area).await?;
    let deleted = sqlx::query("DELETE FROM idempotency_keys")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(deleted.rows_affected())
}
