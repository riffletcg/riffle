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
use futures_util::future::BoxFuture;
use riffle_service_kernel::{Actor, Database, Problem, Tx, db, request, secret};
use serde::Serialize;
use serde_json::Value;
use utoipa::IntoParams;
use utoipa::openapi::path::{Parameter, ParameterBuilder, ParameterIn};
use utoipa::openapi::{ObjectBuilder, Required, Type};

/// The SQL that defines `kernel.install_idempotency()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// The header a client names a write with.
pub const HEADER: &str = "idempotency-key";

/// The longest key a client may send.
pub const KEY_LENGTH_MOST: usize = 255;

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
            .is_some_and(|value| value.is_empty() || value.len() > KEY_LENGTH_MOST)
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

/// An area's write route names the header in its description with `params(Key)`; the
/// service's description then refers every such route to one shared parameter.
impl IntoParams for Key {
    fn into_params(_in: impl Fn() -> Option<ParameterIn>) -> Vec<Parameter> {
        let text = ObjectBuilder::new()
            .schema_type(Type::String)
            .min_length(Some(1))
            .max_length(Some(KEY_LENGTH_MOST));
        let key = ParameterBuilder::new()
            .name("Idempotency-Key")
            .parameter_in(ParameterIn::Header)
            .required(Required::False)
            .description(Some(
                "A key the client chooses for this write, so that it can be sent again safely. \
                 The first result is kept for a day and returned for the same key and body; the \
                 same key with a different body is refused.",
            ))
            .schema(Some(text))
            .build();
        vec![key]
    }
}

/// Do a write once for its key.
///
/// With no key the work simply runs. With one, the first request runs the work and its
/// result is stored; a later request with the same key and the same body gets that result
/// again; and the same key on a different request is refused. Two requests that arrive
/// together cannot both run: the second waits for the first to commit.
///
/// The work is handed the transaction and the request's body, and boxes its future so that
/// a handler awaiting `once` stays `Send`, as axum requires of every handler. What else it
/// uses it takes by value, such as the user's id, or a clone of the area:
///
/// ```ignore
/// let mut tx = area.inner.db.acting_as(&actor).await?;
/// let user = actor.user;
/// let answer = idempotency::once(&mut tx, &actor, &key, new, StatusCode::CREATED, move |tx, new| {
///     Box::pin(async move {
///         let made = sqlx::query!(/* ... user, new ... */).fetch_one(&mut **tx).await?;
///         Ok(View::from(made))
///     })
/// })
/// .await?;
/// tx.commit().await?;
/// Ok(answer)
/// ```
pub async fn once<B, T, F>(
    tx: &mut Tx,
    actor: &Actor,
    key: &Key,
    body: B,
    status: StatusCode,
    work: F,
) -> Result<Response, Problem>
where
    B: Serialize + Send,
    T: Serialize,
    F: for<'t> FnOnce(&'t mut Tx, B) -> BoxFuture<'t, Result<T, Problem>> + Send,
{
    let Some(value) = &key.value else {
        return Ok(answer(status, work(tx, body).await?));
    };
    let written = serde_json::to_string(&body).expect("a request body is plain data");
    let fingerprint = secret::digest(&format!("{} {written}", key.route));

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
        let result = serde_json::to_value(work(tx, body).await?).expect("a result is plain data");
        sqlx::query(
            "UPDATE idempotency_keys SET status = $3, body = $4 WHERE user_id = $1 AND key = $2",
        )
        .bind(actor.user)
        .bind(value)
        .bind(i16::try_from(status.as_u16()).expect("a status is below a thousand"))
        .bind(&result)
        .execute(&mut **tx)
        .await?;
        return Ok(answer(status, result));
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
        .and_then(|status| StatusCode::from_u16(u16::try_from(status).ok()?).ok())
        .unwrap_or(status);
    Ok(answer(status, stored_body.unwrap_or(Value::Null)))
}

/// A write's answer: its result, or nothing when its status says there is none.
fn answer(status: StatusCode, result: impl Serialize) -> Response {
    if status == StatusCode::NO_CONTENT {
        status.into_response()
    } else {
        (status, Json(result)).into_response()
    }
}

/// Delete the keys of one area that are more than a day old. An area keeps keys once its
/// migration calls `kernel.install_idempotency()`; one that does not has none to delete. The
/// database is the relay role's, the only one that may see an expired key that is not its own.
pub async fn sweep(relay: &Database, area: &str) -> sqlx::Result<u64> {
    let mut tx = relay.begin().await?;
    db::enter(&mut tx, area).await?;
    let keeps: bool = sqlx::query_scalar("SELECT to_regclass('idempotency_keys') IS NOT NULL")
        .fetch_one(&mut *tx)
        .await?;
    if !keeps {
        return Ok(0);
    }
    let deleted = sqlx::query("DELETE FROM idempotency_keys")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(deleted.rows_affected())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::extract::State;
    use axum::routing::post;
    use riffle_service_kernel::request::Body;

    use super::*;

    /// A write route as an area writes one. It only has to build: axum refuses a handler whose
    /// future is not `Send`, which is what this keeps from coming back.
    async fn write(
        State(db): State<Database>,
        actor: Actor,
        key: Key,
        Body(body): Body<Value>,
    ) -> Result<Response, Problem> {
        let mut tx = db.acting_as(&actor).await?;
        let user = actor.user;
        let answer = once(
            &mut tx,
            &actor,
            &key,
            body,
            StatusCode::CREATED,
            move |tx, body| {
                Box::pin(async move {
                    let made: String = sqlx::query_scalar("SELECT $1::uuid::text || $2::text")
                        .bind(user.0)
                        .bind(body.to_string())
                        .fetch_one(&mut **tx)
                        .await?;
                    Ok(made)
                })
            },
        )
        .await?;
        tx.commit().await?;
        Ok(answer)
    }

    #[test]
    fn a_handler_that_writes_once_is_one_axum_serves() {
        let _routes: Router<Database> = Router::new().route("/", post(write));
    }
}
