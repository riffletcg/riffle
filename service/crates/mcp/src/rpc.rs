//! JSON-RPC 2.0 as the Model Context Protocol uses it: one message to a request, an id that is
//! a string or a number and never null, and errors by the specification's codes.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

/// A message a client sent.
#[derive(Debug, PartialEq)]
pub(crate) enum Message {
    /// A request, which is answered.
    Request {
        id: Value,
        method: String,
        params: Map<String, Value>,
    },
    /// A notification, or an answer to a request this server never sends, neither of which
    /// is answered.
    Unanswered,
}

impl Message {
    /// Read one message, or say why it is not one.
    pub(crate) fn read(message: Value) -> Result<Self, Error> {
        let Value::Object(mut message) = message else {
            return Err(Error::invalid_request(
                "A message is one JSON-RPC object; this revision of the protocol has no batches.",
            ));
        };
        if message.get("jsonrpc") != Some(&json!("2.0")) {
            return Err(Error::invalid_request(
                "A message names `jsonrpc` as \"2.0\".",
            ));
        }
        let params = match message.remove("params") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(params)) => params,
            Some(_) => return Err(Error::invalid_request("A message's `params` is an object.")),
        };
        match (message.remove("method"), message.remove("id")) {
            (Some(Value::String(method)), Some(id)) if id.is_string() || id.is_number() => {
                Ok(Self::Request { id, method, params })
            }
            (Some(Value::String(_)), Some(_)) => Err(Error::invalid_request(
                "A request's id is a string or a number, and never null.",
            )),
            (Some(Value::String(_)), None) => Ok(Self::Unanswered),
            (None, Some(_)) if message.contains_key("result") || message.contains_key("error") => {
                Ok(Self::Unanswered)
            }
            _ => Err(Error::invalid_request(
                "A message is a request, a notification, or an answer.",
            )),
        }
    }
}

/// A JSON-RPC error: its code and a sentence for the client's developer.
#[derive(Debug, PartialEq)]
pub(crate) struct Error {
    pub(crate) code: i64,
    pub(crate) message: String,
}

impl Error {
    pub(crate) fn parse() -> Self {
        Self {
            code: -32700,
            message: "The body is not JSON.".to_owned(),
        }
    }

    pub(crate) fn invalid_request(message: &str) -> Self {
        Self {
            code: -32600,
            message: message.to_owned(),
        }
    }

    pub(crate) fn method_not_found(method: &str) -> Self {
        Self {
            code: -32601,
            message: format!("This server has no method {method}."),
        }
    }

    pub(crate) fn invalid_params(message: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: message.into(),
        }
    }

    fn body(&self) -> Value {
        json!({ "code": self.code, "message": self.message })
    }
}

/// The answer to a request: its result, or the error it met.
pub(crate) fn answer(id: Value, outcome: Result<Value, Error>) -> Response {
    let body = match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error.body() }),
    };
    Json(body).into_response()
}

/// A message refused before it could be read as a request, so the error names no id.
pub(crate) fn refused(status: StatusCode, error: &Error) -> Response {
    (
        status,
        Json(json!({ "jsonrpc": "2.0", "error": error.body() })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_has_an_id_that_is_never_null() {
        let request = json!({ "jsonrpc": "2.0", "id": 7, "method": "ping" });
        assert_eq!(
            Message::read(request),
            Ok(Message::Request {
                id: json!(7),
                method: "ping".to_owned(),
                params: Map::new()
            })
        );
        let null = json!({ "jsonrpc": "2.0", "id": null, "method": "ping" });
        assert_eq!(Message::read(null).unwrap_err().code, -32600);
    }

    #[test]
    fn notifications_and_answers_are_not_answered_and_batches_are_refused() {
        let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(Message::read(notification), Ok(Message::Unanswered));
        let answer = json!({ "jsonrpc": "2.0", "id": "a", "result": {} });
        assert_eq!(Message::read(answer), Ok(Message::Unanswered));
        let batch = json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]);
        assert_eq!(Message::read(batch).unwrap_err().code, -32600);
        let old = json!({ "jsonrpc": "1.0", "id": 1, "method": "ping" });
        assert_eq!(Message::read(old).unwrap_err().code, -32600);
    }
}
