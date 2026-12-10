//! What every request passes on its way in and every response on its way out: the request's
//! id, the headers that keep a browser safe, who may read a response from another site's
//! page, the time a request may take, and the answer to a panic.

use std::any::Any;
use std::net::SocketAddr;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use futures_util::FutureExt;
use tracing::Instrument;

use crate::Problem;
use crate::request::{Client, Proxies, text};
use crate::secret;

/// The header every response names its request's id in.
pub const REQUEST_ID: &str = "x-request-id";

/// The optional key header the contract reserves (ADR 0037), so that a heavy user can be
/// given a higher limit later without a breaking change. Today nothing reads it: a request
/// that sends it is served exactly as one that does not.
pub const RESERVED_KEY: &str = "riffle-key";

/// The most time a request may take to start its answer: twice the budget of one statement,
/// which `db::bootstrap` sets to five seconds, so that a request waiting for a connection and
/// then running a slow statement is still answered by the statement's own refusal.
pub const TIME_MOST: Duration = Duration::from_secs(10);

/// The headers another site's page may send with a read, and those it may read back.
const SHARED_REQUEST_HEADERS: &str = "accept, if-none-match, riffle-key, traceparent";
const SHARED_RESPONSE_HEADERS: &str = "etag, ratelimit-limit, ratelimit-remaining, \
                                       ratelimit-reset, retry-after, x-request-id, x-riffle-release";

/// HTTPS only, for a year, on this host and every name below it. It is not offered for the
/// browsers' preload list, which cannot easily be left, while the domain may still change.
/// The service sets it itself so that it holds behind any proxy.
const TRANSPORT_SECURITY: &str = "max-age=31536000; includeSubDomains";

tokio::task_local! {
    static CURRENT: RequestId;
}

/// The id one request is known by in its log lines, its problem documents, and its trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestId(String);

impl RequestId {
    /// The id of a request: the trace id of the W3C `traceparent` it carries, so that its log
    /// lines join the caller's trace, or else a new random one in the same form.
    pub fn of(headers: &HeaderMap) -> Self {
        let traced = text(headers, "traceparent").and_then(trace_id);
        Self(traced.map_or_else(
            || {
                let mut bytes = [0u8; 16];
                getrandom::fill(&mut bytes).expect("the operating system gives randomness");
                secret::hex(&bytes)
            },
            str::to_owned,
        ))
    }

    /// The id of the request being served, when there is one.
    pub fn current() -> Option<Self> {
        CURRENT.try_with(Clone::clone).ok()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RequestId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The trace id of a `traceparent` header, when the header is well formed: a version other
/// than `ff`, then 32 lowercase hexadecimal digits that are not all zero.
fn trace_id(traceparent: &str) -> Option<&str> {
    let mut parts = traceparent.trim().split('-');
    let (version, trace) = (parts.next()?, parts.next()?);
    let hex = |text: &str, length: usize| {
        text.len() == length
            && text
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    let usable = hex(version, 2)
        && version != "ff"
        && hex(trace, 32)
        && trace.bytes().any(|byte| byte != b'0');
    usable.then_some(trace)
}

/// Name a request and its client before anything else sees it.
///
/// The request is given its id, which every log line written while it is served carries and
/// every response returns in `X-Request-Id`; and its client is resolved once, trusting the
/// visitor's address that a proxy names only when the proxy is one of `proxies`.
pub async fn identify(
    State(proxies): State<Arc<Proxies>>,
    mut request: Request,
    next: Next,
) -> Response {
    let id = RequestId::of(request.headers());
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    let client = Client::resolve(request.headers(), peer, &proxies);
    request.extensions_mut().insert(client);
    request.extensions_mut().insert(id.clone());

    let span = tracing::info_span!("request", request_id = %id);
    let mut response = CURRENT
        .scope(id.clone(), next.run(request))
        .instrument(span)
        .await;
    let value = HeaderValue::from_str(id.as_str()).expect("an id is hexadecimal");
    response.headers_mut().insert(REQUEST_ID, value);
    response
}

/// The paths another site's page may send any request to, as long as it carries no cookie
/// and so no session: those an outside app calls from its own page, such as OAuth's token
/// endpoint. Every other change must come from the website itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct CrossSite(pub &'static [&'static str]);

/// The mark [`protect`] puts on a request it lets in from another site's page, which
/// [`crate::request::same_origin`] then lets through.
#[derive(Clone, Copy, Debug)]
pub struct FromOtherSite;

/// Set the headers that keep a browser safe on every response, and say which responses
/// another site's page may read.
///
/// A read sent with no credentials is public, so any page may read it (ADR 0037); a request
/// with a cookie or a token is never readable by another site, except on a path open to
/// other sites, where a page sends its own credentials and never a cookie. A response that
/// may hold something private is never stored by a cache unless its route says otherwise:
/// one to a request with credentials, one that sets a cookie, and one to a change. A
/// browser's preflight is answered here, before a request is held to anything else.
pub async fn protect(State(open): State<CrossSite>, mut request: Request, next: Next) -> Response {
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    let credentialed = request.headers().contains_key(header::COOKIE)
        || request.headers().contains_key(header::AUTHORIZATION);
    let preflight = request.method() == Method::OPTIONS
        && request
            .headers()
            .contains_key(header::ACCESS_CONTROL_REQUEST_METHOD);
    let cross_site =
        open.0.contains(&request.uri().path()) && !request.headers().contains_key(header::COOKIE);
    if cross_site {
        request.extensions_mut().insert(FromOtherSite);
    }

    let mut response = if preflight {
        let mut answer = StatusCode::NO_CONTENT.into_response();
        let headers = answer.headers_mut();
        let (methods, sent) = if cross_site {
            (
                HeaderValue::from_static("GET, HEAD, POST"),
                HeaderValue::from_str(&format!(
                    "{SHARED_REQUEST_HEADERS}, authorization, content-type"
                ))
                .expect("header names are a header value"),
            )
        } else {
            (
                HeaderValue::from_static("GET, HEAD"),
                HeaderValue::from_static(SHARED_REQUEST_HEADERS),
            )
        };
        headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, methods);
        headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, sent);
        headers.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("86400"),
        );
        answer
    } else {
        next.run(request).await
    };

    let sets_cookie = response.headers().contains_key(header::SET_COOKIE);
    let headers = response.headers_mut();
    if preflight || cross_site || (reads && !credentialed) {
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
        headers.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static(SHARED_RESPONSE_HEADERS),
        );
    }
    if !reads || credentialed || sets_cookie {
        headers
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    }
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; frame-ancestors 'none'",
        ),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::STRICT_TRANSPORT_SECURITY, TRANSPORT_SECURITY),
    ] {
        headers
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    response
}

/// Answer a request that has not started its answer within `most` with a refusal the caller
/// may retry. Its work is dropped, which rolls back any transaction it held.
pub async fn time_limit(State(most): State<Duration>, request: Request, next: Next) -> Response {
    tokio::time::timeout(most, next.run(request))
        .await
        .unwrap_or_else(|_| Problem::too_slow().into_response())
}

/// Answer a request whose handling panicked as any other failure: with `request.failed`, and
/// the panic's message in the log, never in the answer.
pub async fn catch_panic(request: Request, next: Next) -> Response {
    match AssertUnwindSafe(next.run(request)).catch_unwind().await {
        Ok(response) => response,
        Err(panic) => {
            Problem::internal(format_args!("a panic: {}", message(&*panic))).into_response()
        }
    }
}

fn message(panic: &(dyn Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::middleware::{from_fn, from_fn_with_state};
    use axum::routing::{get, post};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;
    use crate::request::same_origin;

    async fn send(
        routes: Router,
        request: axum::http::Request<Body>,
    ) -> (Response, serde_json::Value) {
        let response = routes.oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or_default();
        (Response::from_parts(parts, Body::empty()), body)
    }

    fn edge(routes: Router) -> Router {
        routes
            .layer(from_fn(catch_panic))
            .layer(from_fn_with_state(CrossSite::default(), protect))
            .layer(from_fn_with_state(Arc::new(Proxies::default()), identify))
    }

    fn request(method: Method, headers: &[(&str, &str)]) -> axum::http::Request<Body> {
        let mut request = axum::http::Request::builder().method(method).uri("/");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.body(Body::empty()).unwrap()
    }

    #[test]
    fn a_request_takes_the_trace_id_of_a_well_formed_traceparent_and_is_given_one_otherwise() {
        let parent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let headers: HeaderMap = [("traceparent", parent)]
            .into_iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()))
            .collect();
        assert_eq!(
            RequestId::of(&headers).as_str(),
            "4bf92f3577b34da6a3ce929d0e0e4736"
        );

        for malformed in [
            "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-4bf92f35",
        ] {
            assert_eq!(trace_id(malformed), None, "{malformed}");
        }
        let (first, second) = (
            RequestId::of(&HeaderMap::new()),
            RequestId::of(&HeaderMap::new()),
        );
        assert_ne!(first, second);
        assert!(trace_id(&format!("00-{first}-00f067aa0ba902b7-01")).is_some());
    }

    #[tokio::test]
    async fn a_panic_is_answered_as_a_failure_that_names_the_request() {
        let routes = edge(Router::new().route(
            "/",
            get(|| async {
                panic!("a made-up fault");
            }),
        ));
        let (response, body) = send(routes, request(Method::GET, &[])).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["code"], "request.failed");
        let id = response.headers()[REQUEST_ID].to_str().unwrap();
        assert_eq!(body["params"]["request_id"], id);
        assert!(!body.to_string().contains("made-up"));
    }

    #[tokio::test]
    async fn a_request_that_takes_too_long_is_refused_as_too_slow() {
        let routes = Router::new()
            .route(
                "/",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    "late"
                }),
            )
            .layer(from_fn_with_state(Duration::from_millis(10), time_limit));
        let (response, body) = send(routes, request(Method::GET, &[])).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["code"], "request.too_slow");
    }

    #[tokio::test]
    async fn every_response_is_protected_and_only_a_public_read_is_shared_with_other_sites() {
        let routes =
            edge(Router::new().route("/", get(|| async { "read" }).post(|| async { "changed" })));

        let (public, _) = send(routes.clone(), request(Method::GET, &[])).await;
        let headers = public.headers();
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(
            headers[header::CONTENT_SECURITY_POLICY],
            "default-src 'none'; frame-ancestors 'none'"
        );
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
        assert_eq!(
            headers[header::STRICT_TRANSPORT_SECURITY],
            TRANSPORT_SECURITY
        );
        assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert!(!headers.contains_key(header::CACHE_CONTROL));

        let (private, _) = send(routes.clone(), request(Method::GET, &[("cookie", "a=b")])).await;
        assert!(
            !private
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );
        assert_eq!(private.headers()[header::CACHE_CONTROL], "no-store");
        let (bearer, _) = send(
            routes.clone(),
            request(Method::GET, &[("authorization", "Bearer x")]),
        )
        .await;
        assert!(
            !bearer
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );

        let (change, _) = send(routes.clone(), request(Method::POST, &[])).await;
        assert_eq!(change.headers()[header::CACHE_CONTROL], "no-store");
        assert!(
            !change
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );

        let preflight = request(
            Method::OPTIONS,
            &[
                ("origin", "https://elsewhere.example"),
                ("access-control-request-method", "GET"),
            ],
        );
        let (answer, _) = send(routes, preflight).await;
        assert_eq!(answer.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            answer.headers()[header::ACCESS_CONTROL_ALLOW_METHODS],
            "GET, HEAD"
        );
        assert!(
            answer.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS]
                .to_str()
                .unwrap()
                .contains(RESERVED_KEY)
        );
    }

    #[tokio::test]
    async fn a_route_open_to_other_sites_takes_their_pages_requests_that_carry_no_cookie() {
        let routes = Router::new()
            .route("/token", post(|| async { "issued" }))
            .route("/", post(|| async { "changed" }))
            .layer(from_fn_with_state(
                Arc::<str>::from("https://riffle.example"),
                same_origin,
            ))
            .layer(from_fn_with_state(CrossSite(&["/token"]), protect));
        let from_elsewhere = |method: Method, path: &str, extra: &[(&str, &str)]| {
            let mut request = axum::http::Request::builder()
                .method(method)
                .uri(path)
                .header("origin", "https://app.example")
                .header("sec-fetch-site", "cross-site");
            for (name, value) in extra {
                request = request.header(*name, *value);
            }
            request.body(Body::empty()).unwrap()
        };

        let (issued, _) = send(routes.clone(), from_elsewhere(Method::POST, "/token", &[])).await;
        assert_eq!(issued.status(), StatusCode::OK);
        assert_eq!(issued.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert_eq!(issued.headers()[header::CACHE_CONTROL], "no-store");

        let with_cookie = from_elsewhere(Method::POST, "/token", &[("cookie", "session=s")]);
        let (refused, body) = send(routes.clone(), with_cookie).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        assert_eq!(body["code"], "request.cross_origin");

        let (refused, _) = send(routes.clone(), from_elsewhere(Method::POST, "/", &[])).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);

        let preflight = from_elsewhere(
            Method::OPTIONS,
            "/token",
            &[("access-control-request-method", "POST")],
        );
        let (answer, _) = send(routes, preflight).await;
        assert_eq!(
            answer.headers()[header::ACCESS_CONTROL_ALLOW_METHODS],
            "GET, HEAD, POST"
        );
        assert!(
            answer.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS]
                .to_str()
                .unwrap()
                .contains("content-type")
        );
    }

    #[tokio::test]
    async fn a_route_that_sets_its_own_cache_rule_keeps_it() {
        let routes = edge(Router::new().route(
            "/",
            get(|| async { ([(header::CACHE_CONTROL, "public, max-age=300")], "release") }),
        ));
        let (response, _) = send(routes, request(Method::GET, &[("cookie", "a=b")])).await;
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "public, max-age=300"
        );
    }
}
