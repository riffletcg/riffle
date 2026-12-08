//! What the authorization server and the resources it issues tokens for say about
//! themselves, at the addresses apps look for them: RFC 8414 for the server, and RFC 9728 for
//! each resource. An agent-tool client finds everything else from these (the Model Context
//! Protocol's authorization rules, 2025-06-18).

use axum::extract::State;
use axum::http::HeaderValue;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::clients::AUTH_METHODS;
use crate::{AREA, Accounts, tokens};

/// What an outside app's token may be for, by the path each is served under, with the name
/// it is shown by: the API, and the agent-tool server. Each is a resource (RFC 8707) named
/// by the service's address and its path, and a token works under its own only.
pub const RESOURCES: &[(&str, &str)] = &[("/v1", "Riffle API"), ("/mcp", "Riffle agent tools")];

/// Where the website shows an app's request to its user.
const CONSENT_PAGE: &str = "/oauth/authorize";

impl Accounts {
    /// The authorization server's identifier, which is the service's own origin.
    pub(crate) fn issuer(&self) -> String {
        self.inner.settings.api.origin().ascii_serialization()
    }

    /// The identifier of the resource served under a path from [`RESOURCES`].
    pub(crate) fn resource(&self, path: &str) -> String {
        format!("{}{path}", self.issuer())
    }

    /// The resource a request to a path is made to, if it is one an app's token can be for.
    pub(crate) fn resource_at(&self, path: &str) -> Option<String> {
        served_under(path).map(|prefix| self.resource(prefix))
    }

    /// Whether an identifier names one of the resources.
    pub(crate) fn is_resource(&self, identifier: &str) -> bool {
        RESOURCES
            .iter()
            .any(|(path, _)| self.resource(path) == identifier)
    }

    /// Where an endpoint of this area is served.
    pub(crate) fn endpoint(&self, path: &str) -> String {
        format!("{}/v1/{AREA}{path}", self.issuer())
    }

    /// The `WWW-Authenticate` challenge of a request to a path that was refused for its
    /// token, or that had none, which names no error (RFC 6750, section 3), naming where the
    /// resource describes itself (RFC 9728, section 5.1).
    pub fn challenge(&self, path: &str, error: Option<&str>, scope: Option<&str>) -> HeaderValue {
        let mut parameters = Vec::new();
        if let Some(error) = error {
            parameters.push(format!("error=\"{error}\""));
        }
        if let Some(scope) = scope {
            parameters.push(format!("scope=\"{scope}\""));
        }
        if let Some(prefix) = served_under(path) {
            parameters.push(format!(
                "resource_metadata=\"{}/.well-known/oauth-protected-resource{prefix}\"",
                self.issuer()
            ));
        }
        let challenge = format!("Bearer {}", parameters.join(", "));
        HeaderValue::from_str(&challenge).expect("a challenge made of known words is a header")
    }

    /// The well-known documents, to be served at the root of the service's address.
    pub fn well_known(&self) -> Router {
        let mut router = Router::new().route(
            "/.well-known/oauth-authorization-server",
            get(authorization_server),
        );
        for (path, name) in RESOURCES {
            router = router.route(
                &format!("/.well-known/oauth-protected-resource{path}"),
                get(move |State(accounts): State<Accounts>| async move {
                    Json(accounts.protected_resource(path, name))
                }),
            );
        }
        router.with_state(self.clone())
    }

    fn protected_resource(&self, path: &str, name: &str) -> Value {
        json!({
            "resource": self.resource(path),
            "resource_name": name,
            "authorization_servers": [self.issuer()],
            "scopes_supported": tokens::scopes().collect::<Vec<_>>(),
            "bearer_methods_supported": ["header"],
        })
    }
}

/// The path from [`RESOURCES`] a request path is under.
fn served_under(path: &str) -> Option<&'static str> {
    RESOURCES.iter().map(|(prefix, _)| *prefix).find(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// The authorization server's metadata (RFC 8414, section 2).
async fn authorization_server(State(accounts): State<Accounts>) -> Json<Value> {
    let consent = accounts
        .inner
        .settings
        .origin
        .join(CONSENT_PAGE)
        .expect("a path joins any origin");
    Json(json!({
        "issuer": accounts.issuer(),
        "authorization_endpoint": consent,
        "token_endpoint": accounts.endpoint("/oauth/token"),
        "registration_endpoint": accounts.endpoint("/oauth/clients"),
        "revocation_endpoint": accounts.endpoint("/oauth/revocation"),
        "scopes_supported": tokens::scopes().collect::<Vec<_>>(),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": AUTH_METHODS,
        "revocation_endpoint_auth_methods_supported": AUTH_METHODS,
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
    }))
}
