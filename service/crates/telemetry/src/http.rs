//! One span per request, and the measures every request is counted in.

use std::time::Instant;

use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram};
use opentelemetry::propagation::{Extractor, TextMapPropagator};
use opentelemetry::trace::TraceContextExt;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use riffle_service_kernel::edge::RequestId;
use tracing::field::Empty;
use tracing_opentelemetry::OpenTelemetrySpanExt;

use crate::areas::traced;

/// The bounds of the buckets a request's duration is counted in, in seconds: those the
/// semantic conventions recommend, with the 200 ms objective's own bound added.
const DURATION_BOUNDS: &[f64] = &[
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.2, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];

/// The measures every request is counted in, taken with the program's meter when the routes
/// are built.
#[derive(Clone)]
pub struct Requests {
    duration: Histogram<f64>,
    refused: Counter<u64>,
}

impl Default for Requests {
    fn default() -> Self {
        let meter = opentelemetry::global::meter(crate::SERVICE);
        Self {
            duration: meter
                .f64_histogram("http.server.request.duration")
                .with_unit("s")
                .with_description("How long each request took to answer, by route and status.")
                .with_boundaries(DURATION_BOUNDS.to_vec())
                .build(),
            refused: meter
                .u64_counter("riffle.rate_limit.refusals")
                .with_description("Requests refused for passing a rate limit, by area.")
                .build(),
        }
    }
}

/// Trace a request and count it.
///
/// Its span is named by its method and route, and carries the route's area, its status, and
/// every area it touched. A `traceparent` the request's id was taken from makes the caller's
/// span its parent. It is counted by route and status, and a refusal for passing a rate
/// limit is counted by area as well.
pub async fn trace(State(requests): State<Requests>, request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = request.method().as_str().to_owned();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str)
        .to_owned();
    let area = area(&route).to_owned();
    let span = tracing::info_span!(
        target: "riffle::http",
        "request",
        otel.name = format!("{method} {route}"),
        otel.kind = "server",
        otel.status_code = Empty,
        http.request.method = method,
        http.route = route,
        http.response.status_code = Empty,
        riffle.area = area,
        riffle.areas = Empty,
    );
    if let Some(caller) = caller(request.headers()) {
        // Only a span the layer sees has a parent to set; without one there is nothing to do.
        let _ = span.set_parent(caller);
    }

    let response = traced(span.clone(), next.run(request)).await;

    let status = response.status();
    span.record("http.response.status_code", status.as_u16());
    if status.is_server_error() {
        span.record("otel.status_code", "error");
    }
    let by_area = KeyValue::new("riffle.area", area);
    requests.duration.record(
        started.elapsed().as_secs_f64(),
        &[
            KeyValue::new("http.request.method", method),
            KeyValue::new("http.route", route),
            KeyValue::new("http.response.status_code", i64::from(status.as_u16())),
            by_area.clone(),
        ],
    );
    if status == StatusCode::TOO_MANY_REQUESTS {
        requests.refused.add(1, &[by_area]);
    }
    response
}

/// The caller's span, when the request's `traceparent` names one in the trace the request's
/// id was taken from. A header the edge did not take its id from is left alone, so the trace
/// is always found by the request's id.
fn caller(headers: &HeaderMap) -> Option<opentelemetry::Context> {
    let context = TraceContextPropagator::new().extract(&Headers(headers));
    let trace = context.span().span_context().trace_id().to_string();
    let joins = RequestId::current().is_some_and(|id| id.as_str() == trace);
    joins.then_some(context)
}

/// The area a route belongs to: the part after `/v1/`, or `service` for a route outside any
/// area's prefix, such as the health check or a well-known document, and for a request no
/// route matched.
fn area(route: &str) -> &str {
    match route
        .strip_prefix("/v1/")
        .and_then(|rest| rest.split_once('/'))
    {
        Some((area, _)) => area,
        None => "service",
    }
}

/// A request's headers, as the propagator reads them.
struct Headers<'a>(&'a HeaderMap);

impl Extractor for Headers<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|value| value.to_str().ok())
    }

    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(|name| name.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::area;

    #[test]
    fn a_route_is_counted_under_its_area() {
        assert_eq!(area("/v1/social/profiles/{handle}"), "social");
        assert_eq!(area("/v1/sync/pull"), "sync");
        assert_eq!(area("/v1/health"), "service");
        assert_eq!(area("/.well-known/oauth-authorization-server"), "service");
        assert_eq!(area("unmatched"), "service");
    }
}
