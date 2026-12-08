//! The agent-tool server: Riffle's API offered to agents as tools, under the Model Context
//! Protocol, revision 2025-06-18, at `/mcp`.
//!
//! It is an official client of the API that runs inside the service (ADR 0037, feature 9).
//! Each tool is one of the API's operations, with its schemas taken from the API's
//! description, and a call is sent to that operation's route in-process, acting for the
//! agent's user and held to the same scopes, limits, and access log as any request. The
//! token the agent sent is never passed on: the route is told who the request acts for,
//! never the credential.
//!
//! What the protocol asks of a server, and where it is kept:
//! - One endpoint takes each JSON-RPC message by POST and answers a request with one JSON
//!   document. There is no event stream and no session, so GET and DELETE are refused with
//!   405 (Streamable HTTP).
//! - A request naming a protocol version in `MCP-Protocol-Version` other than this one is
//!   refused with 400.
//! - The catalog's tools need no grant. A tool that reads a user's data needs the grant they
//!   gave an app for this server's resource, `{issuer}/mcp` (RFC 8707), which the accounts
//!   area checks before the request arrives here. A call without a grant is refused with
//!   401, and one whose grant lacks the scope with 403, each with a challenge naming where
//!   this resource describes itself (RFC 9728).
//! - A personal token the user made for their tools is taken too, held to its own scopes, as
//!   a command-line bridge or a client without OAuth needs. A session's credential, a
//!   browser's cookie or a device's token, is refused with 401, and so is an app's token
//!   issued for the API rather than for this server.
//! - A browser's request from another site is refused by the service's same-origin check
//!   before it arrives here, which is the protocol's check of `Origin`.

#![forbid(unsafe_code)]

mod rpc;
mod tools;

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::rejection::JsonRejection;
use axum::extract::{MatchedPath, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use riffle_service_accounts::{Accounts, ThroughApp};
use riffle_service_kernel::request::text;
use riffle_service_kernel::{Actor, Problem, Via};
use riffle_service_limits::{self as limits, Budget};
use serde_json::{Map, Value, json};
use tower::ServiceExt;

use rpc::{Error, Message};
pub use tools::TOOLS;
use tools::Tools;

/// Where the server is served, which is also the last part of the resource its grants are
/// for.
pub const PATH: &str = "/mcp";

/// The revision of the protocol the server speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// The header a client names the revision it speaks in, after the first message.
const VERSION_HEADER: &str = "mcp-protocol-version";

/// What the server tells an agent about itself when it starts.
const INSTRUCTIONS: &str = "Riffle's data on trading card games: search a game's items, \
    read an item's printings, rulings, and legality, sets, prices, and the metagame. The \
    data comes from Riffle's releases; read_release gives the terms it is shown under and the \
    notice each source asks for. Reading needs no sign-in. Tools that read a user's own data \
    need the grant the user gave this app.";

/// The agent-tool server, as the binary holds it.
#[derive(Clone)]
pub struct Mcp {
    inner: Arc<Inner>,
}

struct Inner {
    tools: Tools,
    initialized: Value,
    api: Router,
    accounts: Accounts,
}

impl Mcp {
    /// The server over the API's description and the API's routes as they are before the
    /// service's own checks wrap them, which are what each call is sent to. It fails when a
    /// tool names an operation the description does not have.
    pub fn new(
        description: &utoipa::openapi::OpenApi,
        api: Router,
        accounts: Accounts,
    ) -> Result<Self, String> {
        let description = serde_json::to_value(description)
            .map_err(|error| format!("the API's description is not JSON: {error}"))?;
        let initialized = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": {
                "name": "riffle",
                "title": "Riffle",
                "version": description["info"]["version"],
            },
            "instructions": INSTRUCTIONS,
        });
        Ok(Self {
            inner: Arc::new(Inner {
                tools: Tools::from_description(&description)?,
                initialized,
                api,
                accounts,
            }),
        })
    }

    /// The server's route, held to a budget. Every message counts as a read: what a tool
    /// changes is counted again by its own area as a write.
    pub fn router(&self, budget: Budget) -> Router {
        let budget = Budget {
            write: budget.read,
            ..budget
        };
        Router::new()
            .route(PATH, post(receive).get(no_stream).delete(no_stream))
            .layer(from_fn_with_state(budget, limits::enforce))
            .with_state(self.clone())
    }

    /// A refusal with the challenge that tells an agent where to get a grant, or which scope
    /// its grant lacks.
    fn challenged(&self, problem: Response, error: Option<&str>, scope: Option<&str>) -> Response {
        let challenge = self.inner.accounts.challenge(PATH, error, scope);
        ([(header::WWW_AUTHENTICATE, challenge)], problem).into_response()
    }

    /// Answer one request.
    async fn answer(
        &self,
        parts: &Parts,
        id: Value,
        method: &str,
        params: Map<String, Value>,
    ) -> Response {
        let outcome = match method {
            "initialize" => Ok(self.inner.initialized.clone()),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.inner.tools.list()),
            "tools/call" => return self.call(parts, id, &params).await,
            _ => Err(Error::method_not_found(method)),
        };
        rpc::answer(id, outcome)
    }

    /// Call a tool: send its request to the API as the agent's user, and give back the
    /// answer, or refuse the call as the API refused the request.
    async fn call(&self, parts: &Parts, id: Value, params: &Map<String, Value>) -> Response {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return rpc::answer(id, Err(Error::invalid_params("A call names its tool.")));
        };
        let Some(tool) = self.inner.tools.get(name) else {
            let unknown = Error::invalid_params(format!("Unknown tool: {name}"));
            return rpc::answer(id, Err(unknown));
        };
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(arguments)) => arguments.clone(),
            Some(_) => {
                let refused = Error::invalid_params("A call's arguments are an object.");
                return rpc::answer(id, Err(refused));
            }
        };
        let request = match tool.request(&arguments) {
            Ok(request) => self.acting_as(parts, request),
            Err(message) => return rpc::answer(id, Err(Error::invalid_params(message))),
        };
        let answered = match self.inner.api.clone().oneshot(request).await {
            Ok(answered) => answered,
            Err(never) => match never {},
        };
        let status = answered.status();
        let body = match to_bytes(answered.into_body(), usize::MAX).await {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            Err(error) => return Problem::internal(error).into_response(),
        };
        if status == StatusCode::UNAUTHORIZED {
            return self.challenged(problem(status, body), None, None);
        }
        if status == StatusCode::FORBIDDEN && body["code"] == "request.scope_required" {
            let scope = body["params"]["scope"].as_str().map(str::to_owned);
            let refused = problem(status, body);
            return self.challenged(refused, Some("insufficient_scope"), scope.as_deref());
        }
        rpc::answer(id, Ok(result(status.is_success(), body)))
    }

    /// A tool's request, carrying what the service learned of the agent's request (who it
    /// acts for, its client, and its id) and none of its credentials.
    fn acting_as(&self, parts: &Parts, mut request: Request<Body>) -> Request<Body> {
        let mut extensions = parts.extensions.clone();
        // The route matches its own path; the one matched here would be prefixed to it.
        extensions.remove::<MatchedPath>();
        *request.extensions_mut() = extensions;
        if let Some(agent) = parts.headers.get(header::USER_AGENT) {
            request
                .headers_mut()
                .insert(header::USER_AGENT, agent.clone());
        }
        request
    }
}

/// A refusal the API gave, given back as it was.
fn problem(status: StatusCode, body: Value) -> Response {
    let kind = HeaderValue::from_static("application/problem+json");
    (status, [(header::CONTENT_TYPE, kind)], body.to_string()).into_response()
}

/// A tool's result: the API's answer as text, and as structured content when it is an
/// object, or the API's refusal as an error the agent reads.
fn result(succeeded: bool, body: Value) -> Value {
    let mut result = json!({
        "content": [{ "type": "text", "text": body.to_string() }],
        "isError": !succeeded,
    });
    if succeeded && body.is_object() {
        result["structuredContent"] = body;
    }
    result
}

/// Take one message.
async fn receive(
    State(mcp): State<Mcp>,
    parts: Parts,
    message: Result<Json<Value>, JsonRejection>,
) -> Response {
    let personal = |actor: &Actor| matches!(actor.via, Via::Token { .. });
    let foreign = parts.extensions.get::<ThroughApp>().is_none()
        && parts
            .extensions
            .get::<Actor>()
            .is_some_and(|actor| !personal(actor));
    if foreign {
        let refused = Problem::new(
            StatusCode::UNAUTHORIZED,
            "mcp.grant_required",
            "The agent tools take a token issued for them, through a grant the user gives, or a personal token.",
        );
        return mcp.challenged(refused.into_response(), Some("invalid_token"), None);
    }
    if let Some(version) = text(&parts.headers, VERSION_HEADER)
        && version != PROTOCOL_VERSION
    {
        let refused = Error::invalid_request(&format!(
            "This server speaks revision {PROTOCOL_VERSION} of the protocol."
        ));
        return rpc::refused(StatusCode::BAD_REQUEST, &refused);
    }
    let message = match message {
        Ok(Json(message)) => message,
        Err(rejection) if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return Problem::from(rejection).into_response();
        }
        Err(_) => return rpc::refused(StatusCode::BAD_REQUEST, &Error::parse()),
    };
    match Message::read(message) {
        Ok(Message::Request { id, method, params }) => {
            mcp.answer(&parts, id, &method, params).await
        }
        Ok(Message::Unanswered) => StatusCode::ACCEPTED.into_response(),
        Err(error) => rpc::refused(StatusCode::BAD_REQUEST, &error),
    }
}

/// The server sends nothing unasked, so it offers no stream to listen on and keeps no
/// session to end.
async fn no_stream() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, HeaderValue::from_static("POST"))],
    )
        .into_response()
}
