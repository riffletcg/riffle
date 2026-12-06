//! Rate limits, counted per account, token, or address.
//!
//! Requests from nobody in particular are counted at the edge. The service counts what the
//! edge cannot tell apart: the requests of one account or one token, and the attempts on one
//! sign-in. Counters live behind [`Store`], in Postgres at the start, so a key-value store
//! can take them over without a change to any caller.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::request::Client;
use riffle_service_kernel::{Actor, Database, Problem, Via, db};

/// The SQL that defines `kernel.install_rate_counters()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// How many requests a subject may make in each window of time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    /// What is being counted, which keeps one limit's counters apart from another's.
    pub name: &'static str,
    pub requests: u32,
    pub window: Duration,
}

impl Limit {
    pub const fn per_minute(name: &'static str, requests: u32) -> Self {
        Self {
            name,
            requests,
            window: Duration::from_secs(60),
        }
    }
}

/// What a subject has left in the current window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Allowance {
    pub limit: u32,
    pub remaining: u32,
    /// Seconds until the window ends.
    pub reset: u64,
}

impl Allowance {
    /// Advertise the allowance on a response.
    pub fn advertise(&self, response: &mut Response) {
        let headers = response.headers_mut();
        headers.insert("ratelimit-limit", HeaderValue::from(self.limit));
        headers.insert("ratelimit-remaining", HeaderValue::from(self.remaining));
        headers.insert("ratelimit-reset", HeaderValue::from(self.reset));
    }
}

/// Where the counters are kept.
#[async_trait]
pub trait Store: Send + Sync {
    /// Count one more request for a subject in the current window, and return the count so
    /// far and the seconds until the window ends.
    async fn hit(&self, subject: &str, window: Duration) -> Result<(u32, u64), Problem>;
}

/// Counters in the rate table of one area's schema.
pub struct Postgres(pub Database);

#[async_trait]
impl Store for Postgres {
    async fn hit(&self, subject: &str, window: Duration) -> Result<(u32, u64), Problem> {
        let seconds = window.as_secs_f64();
        let (count, reset): (i32, f64) = sqlx::query_as(
            "INSERT INTO rate_counters (subject, window_start, count) \
             VALUES ($1, to_timestamp(floor(extract(epoch FROM now()) / $2) * $2), 1) \
             ON CONFLICT (subject, window_start) DO UPDATE SET count = rate_counters.count + 1 \
             RETURNING count, (extract(epoch FROM window_start) + $2 - extract(epoch FROM now()))::float8",
        )
        .bind(subject)
        .bind(seconds)
        .fetch_one(self.0.pool())
        .await?;
        Ok((count as u32, reset.max(0.0).ceil() as u64))
    }
}

/// Counts requests against limits.
#[derive(Clone)]
pub struct Limiter {
    store: Arc<dyn Store>,
}

impl Limiter {
    pub fn new(store: impl Store + 'static) -> Self {
        Self {
            store: Arc::new(store),
        }
    }

    /// Count a request, and refuse it when the subject has used up the limit.
    pub async fn check(&self, limit: &Limit, subject: &str) -> Result<Allowance, Problem> {
        let counted = format!("{}:{subject}", limit.name);
        let (count, reset) = self.store.hit(&counted, limit.window).await?;
        if count > limit.requests {
            return Err(Problem::rate_limited(reset.max(1)));
        }
        Ok(Allowance {
            limit: limit.requests,
            remaining: limit.requests - count,
            reset,
        })
    }
}

/// The limits one area's routes are held to.
#[derive(Clone)]
pub struct Budget {
    pub limiter: Limiter,
    /// For a request that only reads.
    pub read: Limit,
    /// For a request that changes something.
    pub write: Limit,
}

/// Count each signed-in request against its account or token, and advertise what is left.
/// A request from nobody signed in passes: those are counted at the edge.
pub async fn enforce(State(budget): State<Budget>, request: Request, next: Next) -> Response {
    let Some(actor) = request.extensions().get::<Actor>() else {
        return next.run(request).await;
    };
    let subject = match &actor.via {
        Via::Session { .. } => format!("user:{}", actor.user),
        Via::Token { token_id, .. } => format!("token:{token_id}"),
    };
    let reads = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let limit = if reads { &budget.read } else { &budget.write };
    match budget.limiter.check(limit, &subject).await {
        Ok(allowance) => {
            let mut response = next.run(request).await;
            allowance.advertise(&mut response);
            response
        }
        Err(problem) => problem.into_response(),
    }
}

/// What an address is counted under when nobody is signed in.
pub fn address_subject(client: &Client) -> String {
    format!("address:{}", client.rate_key())
}

/// Delete one area's counters for windows long past. The database is the relay role's.
pub async fn sweep(relay: &Database, area: &str) -> sqlx::Result<u64> {
    let mut tx = relay.begin().await?;
    db::enter(&mut tx, area).await?;
    let deleted = sqlx::query("DELETE FROM rate_counters")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(deleted.rows_affected())
}
