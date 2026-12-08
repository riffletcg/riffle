//! How an answer read from a release is sent: it names the release, and says how long a
//! cache may keep it.

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::request::text;
use riffle_service_kernel::{Actor, secret};
use serde::Serialize;

/// The header every answer read from a release names the release in.
pub const RELEASE_HEADER: &str = "x-riffle-release";

/// An answer read from a release: it carries the release's name, may be kept by any cache
/// until the release changes, and is not sent again to a client that already has it.
pub fn released(release: &str, request: &HeaderMap, body: impl Serialize) -> Response {
    not_modified(release, request)
        .unwrap_or_else(|| (release_headers(release), Json(body)).into_response())
}

/// The answer to a client that already has what a release answers, if it has, sent before
/// anything is read for it.
pub fn not_modified(release: &str, request: &HeaderMap) -> Option<Response> {
    let tag = entity_tag(release);
    (text(request, header::IF_NONE_MATCH.as_str()) == Some(tag.as_str()))
        .then(|| (StatusCode::NOT_MODIFIED, release_headers(release)).into_response())
}

/// An answer read from a release that also shows what moderation, people's claims, and the
/// reader's blocks let the reader see, which change while the release is served. It carries
/// the release's name. A signed-out reader's answer is tagged by what it says, and a cache
/// checks it with the service each time before using it, so a hide shows at once. A signed-in
/// reader's answer, shaped by their own blocks, is kept by no cache. Both vary by the headers
/// that say who reads, so no cache gives one reader's answer to another.
pub fn moderated(
    release: &str,
    request: &HeaderMap,
    reader: Option<&Actor>,
    body: impl Serialize,
) -> Response {
    let vary = HeaderValue::from_static("authorization, cookie");
    if reader.is_some() {
        let mut headers = answer_headers(release, None, "no-store");
        headers.insert(header::VARY, vary);
        return (headers, Json(body)).into_response();
    }
    let said = serde_json::to_vec(&body).expect("an answer is plain data");
    let tag = format!("\"{}\"", secret::digest_of(&said));
    let mut headers = answer_headers(release, Some(&tag), "no-cache");
    headers.insert(header::VARY, vary);
    if text(request, header::IF_NONE_MATCH.as_str()) == Some(tag.as_str()) {
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    (headers, said).into_response()
}

/// A release's name as an entity tag.
fn entity_tag(release: &str) -> String {
    format!("\"{release}\"")
}

/// The headers of every answer read from a release and kept until the release changes.
fn release_headers(release: &str) -> HeaderMap {
    answer_headers(release, Some(&entity_tag(release)), "public, max-age=300")
}

/// The headers of an answer read from a release: its name, the answer's entity tag if it
/// has one, and how a cache may keep it.
fn answer_headers(release: &str, tag: Option<&str>, kept: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in [
        (RELEASE_HEADER, Some(release)),
        (header::ETAG.as_str(), tag),
    ] {
        if let (Ok(name), Some(Ok(value))) = (
            header::HeaderName::try_from(name),
            value.map(HeaderValue::from_str),
        ) {
            headers.insert(name, value);
        }
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(kept));
    headers
}
