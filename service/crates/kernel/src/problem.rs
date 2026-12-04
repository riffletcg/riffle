//! Refusals and failures, as problem documents (RFC 9457).
//!
//! A problem carries a code and its parameters and never prose a client must read: the code
//! is the key of its message in each client's message file, as the core's codes are. Where
//! the core judged the input, such as a search expression, what the core returned travels in
//! `errors` unchanged.

use std::collections::BTreeMap;

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One refusal or failure. It is kept behind a pointer so that a result which is usually a
/// success stays small.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(transparent)]
pub struct Problem(Box<ProblemDocument>);

impl std::ops::Deref for Problem {
    type Target = ProblemDocument;

    fn deref(&self) -> &ProblemDocument {
        &self.0
    }
}

/// The document a problem is sent as.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ProblemDocument {
    /// The problem's kind as a URI: `urn:riffle:problem:` and the code.
    #[serde(rename = "type")]
    pub kind: String,
    /// The kind in a few words of English, for a person reading a log.
    pub title: String,
    pub status: u16,
    /// The stable code, such as `accounts.link_expired`.
    pub code: String,
    /// The values the code's message is filled with.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Value>,
    /// What the core found wrong with the input, as the core wrote it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Value>,
    /// Seconds to wait before trying again, sent as `Retry-After`.
    #[serde(skip)]
    pub retry_after: Option<u64>,
}

impl Problem {
    pub fn new(status: StatusCode, code: &str, title: &str) -> Self {
        Self(Box::new(ProblemDocument {
            kind: format!("urn:riffle:problem:{code}"),
            title: title.to_owned(),
            status: status.as_u16(),
            code: code.to_owned(),
            params: BTreeMap::new(),
            errors: Vec::new(),
            retry_after: None,
        }))
    }

    /// The same problem with one more value for its message.
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.0.params.insert(name.to_owned(), value.into());
        self
    }

    /// The same problem carrying what the core found.
    pub fn with_errors<T: Serialize>(mut self, errors: &[T]) -> Self {
        self.0.errors = errors
            .iter()
            .map(|error| serde_json::to_value(error).expect("the core's results are plain data"))
            .collect();
        self
    }

    /// The request is malformed or names something that cannot be.
    pub fn invalid(code: &str, title: &str) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, code, title)
    }

    /// Nobody is signed in and the request needs someone to be.
    pub fn unauthenticated() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "request.sign_in_required",
            "Sign in to do this.",
        )
    }

    /// Someone is signed in and may not do this.
    pub fn forbidden() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "request.not_allowed",
            "This account may not do this.",
        )
    }

    /// The user must prove who they are again first.
    pub fn reauthenticate() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "request.reauthentication_required",
            "Sign in again to do this.",
        )
    }

    /// There is no such thing, or none the caller may see: the two are never told apart.
    pub fn not_found() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "request.not_found",
            "There is nothing here.",
        )
    }

    /// What the request needs is not running, or not configured in this copy of the service.
    pub fn unavailable(code: &str, title: &str) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, code, title)
    }

    /// The request conflicts with what is already stored.
    pub fn conflict(code: &str, title: &str) -> Self {
        Self::new(StatusCode::CONFLICT, code, title)
    }

    /// The caller has sent too many requests.
    pub fn rate_limited(retry_after: u64) -> Self {
        let mut problem = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "request.rate_limited",
            "Too many requests.",
        )
        .with("retry_after", retry_after);
        problem.0.retry_after = Some(retry_after);
        problem
    }

    /// Something failed that the caller could not have prevented. The cause is logged and
    /// never sent.
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        tracing::error!(%cause, "a request failed");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "request.failed",
            "The service could not do this.",
        )
    }

    pub fn status(&self) -> StatusCode {
        StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl From<sqlx::Error> for Problem {
    fn from(error: sqlx::Error) -> Self {
        match error {
            // A statement stopped by its time budget is the caller's to retry.
            sqlx::Error::Database(database) if database.code().as_deref() == Some("57014") => {
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "request.too_slow",
                    "The request took longer than its budget.",
                )
            }
            other => Self::internal(other),
        }
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let body = serde_json::to_vec(&self).expect("a problem is plain data");
        let mut response = (self.status(), body).into_response();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let Some(seconds) = self.retry_after {
            headers.insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

/// Say in a service description that every route may answer with a problem document: one
/// place, so no route can forget to.
pub fn document(description: &mut utoipa::openapi::OpenApi) {
    use utoipa::openapi::{ContentBuilder, Ref, ResponseBuilder};
    use utoipa::{PartialSchema, ToSchema};

    let name = ProblemDocument::name();
    let refusal = ResponseBuilder::new()
        .description("The request was refused or failed. The body says why, by a code.")
        .content(
            "application/problem+json",
            ContentBuilder::new()
                .schema(Some(Ref::from_schema_name(name.as_ref())))
                .build(),
        )
        .build();
    description
        .components
        .get_or_insert_default()
        .schemas
        .insert(name.into_owned(), ProblemDocument::schema());
    for item in description.paths.paths.values_mut() {
        let operations = [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.patch,
            &mut item.head,
        ];
        for operation in operations.into_iter().flatten() {
            operation
                .responses
                .responses
                .insert("default".to_owned(), refusal.clone().into());
        }
    }
}

/// Whether a database error is a broken uniqueness rule, which an area turns into a conflict
/// of its own.
pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(database) if database.is_unique_violation())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_written_as_the_standard_document_with_its_code() {
        let problem = Problem::rate_limited(7);
        let document = serde_json::to_value(&problem).unwrap();
        assert_eq!(document["type"], "urn:riffle:problem:request.rate_limited");
        assert_eq!(document["status"], 429);
        assert_eq!(document["params"]["retry_after"], 7);

        let response = problem.into_response();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/problem+json"
        );
        assert_eq!(response.headers()[header::RETRY_AFTER], "7");
    }
}
