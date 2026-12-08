//! Rate limits, counted per account, token, or address.
//!
//! Requests from nobody in particular are counted first at Cloudflare, per IPv4 address and
//! per IPv6 /64. The service counts what the edge cannot tell apart: the requests of one
//! account or one token, and the attempts on one sign-in. It also counts each address itself,
//! against a generous limit, so that a request reaching the service around the edge is still
//! held to one. Counters live behind [`Store`], in Postgres at the start, at the cost of one
//! upsert per request, so a key-value store can take them over without a change to any caller.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use riffle_core_api::saturate;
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
    /// Advertise the allowance on a response, unless a stricter limit on the route already
    /// did.
    pub fn advertise(&self, response: &mut Response) {
        let headers = response.headers_mut();
        if headers.contains_key("ratelimit-limit") {
            return;
        }
        headers.insert("ratelimit-limit", HeaderValue::from(self.limit));
        headers.insert("ratelimit-remaining", HeaderValue::from(self.remaining));
        headers.insert("ratelimit-reset", HeaderValue::from(self.reset));
    }
}

/// Where the counters are kept.
#[async_trait]
pub trait Store: Send + Sync {
    /// Count one more request for a subject, and return how many it has made in the window
    /// that ends now and the seconds until the current window ends.
    async fn hit(&self, subject: &str, window: Duration) -> Result<(u32, u64), Problem>;
}

/// How many requests a subject has made in the window that ends now, from the counts of the
/// current fixed window and the one before, a share `elapsed` of the way into the current
/// one. The earlier window's requests are taken as spread evenly across it, so the share the
/// sliding window still covers is counted, rounded up. Fixed windows alone let a subject make
/// twice its limit across a boundary; this sliding-window counter, which Cloudflare's rate
/// limiting uses, holds it near the limit at the cost of one more number per subject.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the share counted lies between zero and `previous`, and a float's cast saturates"
)]
fn sliding(current: u32, previous: u32, elapsed: f64) -> u32 {
    let covered = 1.0 - elapsed.clamp(0.0, 1.0);
    current.saturating_add((f64::from(previous) * covered).ceil() as u32)
}

/// Counters in the rate table of one area's schema: one row per subject and fixed window.
pub struct Postgres(pub Database);

#[async_trait]
impl Store for Postgres {
    async fn hit(&self, subject: &str, window: Duration) -> Result<(u32, u64), Problem> {
        let seconds = window.as_secs_f64();
        let (current, previous, elapsed): (i32, i32, f64) = sqlx::query_as(
            "WITH counted AS ( \
                 INSERT INTO rate_counters (subject, window_start, count) \
                 VALUES ($1, to_timestamp(floor(extract(epoch FROM now()) / $2) * $2), 1) \
                 ON CONFLICT (subject, window_start) DO UPDATE SET count = rate_counters.count + 1 \
                 RETURNING count, window_start \
             ) \
             SELECT counted.count, coalesce(previous.count, 0), \
                    (extract(epoch FROM now() - counted.window_start) / $2)::float8 \
             FROM counted LEFT JOIN rate_counters AS previous \
                 ON previous.subject = $1 \
                 AND previous.window_start = counted.window_start - make_interval(secs => $2)",
        )
        .bind(subject)
        .bind(seconds)
        .fetch_one(self.0.pool())
        .await?;
        let count = sliding(saturate(current), saturate(previous), elapsed);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the seconds left are at least zero, and a float's cast saturates"
        )]
        let reset = (seconds * (1.0 - elapsed)).max(0.0).ceil() as u64;
        Ok((count, reset))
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
    /// For a signed-in request that only reads.
    pub read: Limit,
    /// For a signed-in request that changes something.
    pub write: Limit,
    /// For a request from nobody signed in, per address.
    pub anonymous: Limit,
    /// For a route that lists other people's public content, on top of the others, which is
    /// lower than fetching one thing by its link (ADR 0037).
    pub listing: Limit,
}

/// Who a request was counted under, and against which budget, for a route's own limit.
#[derive(Clone)]
struct Counted {
    budget: Budget,
    subject: String,
}

/// Count each request against its account, token, or address, and advertise what is left.
pub async fn enforce(State(budget): State<Budget>, mut request: Request, next: Next) -> Response {
    let reads = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let (subject, limit) = match request.extensions().get::<Actor>() {
        Some(actor) => {
            let subject = match &actor.via {
                Via::Session { .. } => format!("user:{}", actor.user),
                Via::Token { token_id, .. } => format!("token:{token_id}"),
            };
            (subject, if reads { budget.read } else { budget.write })
        }
        None => (
            address_subject(&Client::of_request(request.headers(), request.extensions())),
            budget.anonymous,
        ),
    };
    match budget.limiter.check(&limit, &subject).await {
        Ok(allowance) => {
            request.extensions_mut().insert(Counted { budget, subject });
            let mut response = next.run(request).await;
            allowance.advertise(&mut response);
            response
        }
        Err(problem) => problem.into_response(),
    }
}

/// Hold a route that lists other people's public content to the listing limit as well, when
/// it is read. An area layers it on those routes alone, inside its budget:
/// `.route_layer(axum::middleware::from_fn(riffle_service_limits::listing))`; a change sent
/// to the same path, such as a new comment, is not a listing and is not counted again.
pub async fn listing(request: Request, next: Next) -> Response {
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    let counted = request.extensions().get::<Counted>().cloned();
    let Some(Counted { budget, subject }) = counted.filter(|_| reads) else {
        return next.run(request).await;
    };
    let counted = format!("listing:{subject}");
    match budget.limiter.check(&budget.listing, &counted).await {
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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use axum::Router;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::middleware::{from_fn, from_fn_with_state};
    use axum::routing::get;
    use riffle_service_kernel::request::Proxies;
    use tower::ServiceExt;

    use super::*;

    #[test]
    fn a_window_slides_so_a_boundary_does_not_double_the_limit() {
        // Just past a boundary, the whole limit spent at the end of the window before.
        assert_eq!(sliding(1, 20, 0.01), 21);
        // Halfway on, half of it still counts.
        assert_eq!(sliding(10, 20, 0.5), 20);
        // A whole window on, none of it does.
        assert_eq!(sliding(1, 20, 1.0), 1);
    }

    /// Counters in memory, in one window that never ends.
    #[derive(Default)]
    struct Counters(Mutex<HashMap<String, u32>>);

    #[async_trait]
    impl Store for Counters {
        async fn hit(&self, subject: &str, _window: Duration) -> Result<(u32, u64), Problem> {
            let mut counts = self.0.lock().unwrap();
            let count = counts.entry(subject.to_owned()).or_default();
            *count += 1;
            Ok((*count, 60))
        }
    }

    fn routes() -> Router {
        let budget = Budget {
            limiter: Limiter::new(Counters::default()),
            read: Limit::per_minute("read", 100),
            write: Limit::per_minute("write", 100),
            anonymous: Limit::per_minute("anonymous", 3),
            listing: Limit::per_minute("listing", 1),
        };
        let listings = Router::new()
            .route(
                "/public",
                get(|| async { "everyone's" }).post(|| async { "added" }),
            )
            .route_layer(from_fn(listing));
        Router::new()
            .route("/item", get(|| async { "one" }))
            .merge(listings)
            .layer(from_fn_with_state(budget, enforce))
    }

    async fn status(routes: &Router, call: (Method, &str), address: &str) -> (StatusCode, String) {
        let proxies: Proxies = "127.0.0.1".parse().unwrap();
        let peer = Some(std::net::SocketAddr::from(([127, 0, 0, 1], 40000)));
        let headers = [("cf-connecting-ip", address)]
            .into_iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()))
            .collect();
        let (method, path) = call;
        let mut request = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        request
            .extensions_mut()
            .insert(Client::resolve(&headers, peer, &proxies));
        let response = routes.clone().oneshot(request).await.unwrap();
        let remaining = response
            .headers()
            .get("ratelimit-remaining")
            .map(|value| value.to_str().unwrap().to_owned())
            .unwrap_or_default();
        (response.status(), remaining)
    }

    #[tokio::test]
    async fn an_address_is_held_to_the_anonymous_limit_and_a_listing_to_a_lower_one() {
        let routes = routes();
        let (item, public) = ((Method::GET, "/item"), (Method::GET, "/public"));
        for remaining in ["2", "1", "0"] {
            assert_eq!(
                status(&routes, item.clone(), "203.0.113.1").await,
                (StatusCode::OK, remaining.to_owned())
            );
        }
        let (refused, _) = status(&routes, item.clone(), "203.0.113.1").await;
        assert_eq!(refused, StatusCode::TOO_MANY_REQUESTS);

        assert_eq!(
            status(&routes, public.clone(), "203.0.113.2").await,
            (StatusCode::OK, "0".to_owned())
        );
        let (listed_again, _) = status(&routes, public.clone(), "203.0.113.2").await;
        assert_eq!(listed_again, StatusCode::TOO_MANY_REQUESTS);
        let (one_item, _) = status(&routes, item.clone(), "203.0.113.2").await;
        assert_eq!(one_item, StatusCode::OK);
        let (added, _) = status(&routes, (Method::POST, "/public"), "203.0.113.3").await;
        assert_eq!(added, StatusCode::OK);
        let (listed, _) = status(&routes, public, "203.0.113.3").await;
        assert_eq!(listed, StatusCode::OK);
    }
}
