//! Apps registering themselves (RFC 7591), the addresses they may be sent back to, and how
//! an app proves which it is at the token and revocation endpoints (RFC 6749, section 2.3).

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use riffle_service_kernel::request::{Client, text};
use riffle_service_kernel::{Result, secret};
use serde::{Deserialize, Serialize};
use url::{Host, Url, form_urlencoded};
use utoipa::ToSchema;

use super::{Refusal, no_store};
use crate::{Accounts, shape};

const CLIENT_ID: &str = "rfgi";
const CLIENT_SECRET: &str = "rfgs";

/// How a client may prove which it is at the token endpoint: by nothing but PKCE, as a
/// public client does, or by its secret in either of the two ways RFC 6749 names.
pub(crate) const AUTH_METHODS: &[&str] = &["none", "client_secret_basic", "client_secret_post"];

/// The grants a client may register for. There is no implicit grant and no password grant.
const GRANT_TYPES: &[&str] = &["authorization_code", "refresh_token"];

/// The most addresses a client may register, and the longest each may be.
const MOST_REDIRECTS: usize = 10;
const LONGEST_ADDRESS: usize = 2000;

/// An app registering itself (RFC 7591, section 2). Metadata the service does not use is
/// ignored, as the RFC asks.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ClientRegistration {
    /// Every address the user may be sent back to, one to ten: `https`, `http` on a loopback
    /// address, or a scheme the app owns, named by a reversed domain (RFC 8252, section 7).
    pub redirect_uris: Vec<String>,
    /// The app's name, as the user is shown it.
    pub client_name: Option<String>,
    /// The app's home page, as the user is shown it.
    pub client_uri: Option<String>,
    /// `none` for a public client; `client_secret_basic`, the default, or
    /// `client_secret_post` for one given a secret.
    pub token_endpoint_auth_method: Option<String>,
    /// `authorization_code`, and `refresh_token` if the app refreshes.
    pub grant_types: Option<Vec<String>>,
    /// Only `code`.
    pub response_types: Option<Vec<String>>,
}

/// A registered app (RFC 7591, section 3.2.1).
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RegisteredClient {
    /// The id the app names itself by.
    pub client_id: String,
    /// For a confidential client: the secret, which is shown only now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// When the client was registered, in seconds since 1970.
    pub client_id_issued_at: i64,
    /// For a confidential client: 0, since its secret does not expire.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret_expires_at: Option<i64>,
    /// The addresses registered, as they were sent.
    pub redirect_uris: Vec<String>,
    /// The app's name, as the user is shown it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// The app's home page, as the user is shown it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_uri: Option<String>,
    /// How the app proves which it is at the token endpoint.
    pub token_endpoint_auth_method: String,
    /// The grants the app may use.
    pub grant_types: Vec<String>,
    /// Always `code`.
    pub response_types: Vec<String>,
}

/// A client as it is stored.
pub(crate) struct Registered {
    pub client_id: String,
    pub secret_sha256: Option<String>,
    pub name: Option<String>,
    pub uri: Option<String>,
    pub redirect_uris: Vec<String>,
    pub verified: bool,
}

/// Whether an app may register an address to be sent back to: an absolute address with no
/// fragment and no user, that is `https`; `http` on a loopback address, for a native app
/// that listens on one; or a scheme the app owns, named by a reversed domain such as
/// `com.example.app`, for one that opens by its scheme (RFC 9700, section 2.1; RFC 8252,
/// sections 7.1 and 7.3).
pub(crate) fn redirect_allowed(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let plain = address.len() <= LONGEST_ADDRESS
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    plain
        && match url.scheme() {
            "https" => url.host().is_some(),
            "http" => loopback(&url),
            scheme => scheme.contains('.'),
        }
}

fn loopback(url: &Url) -> bool {
    url.scheme() == "http"
        && match url.host() {
            Some(Host::Ipv4(address)) => address.is_loopback(),
            Some(Host::Ipv6(address)) => address.is_loopback(),
            _ => false,
        }
}

/// Whether the address a request names is one the client registered: the same text, or,
/// on a loopback address, the same but for the port, which a native app picks each time.
pub(crate) fn redirect_matches(registered: &str, given: &str) -> bool {
    if registered == given {
        return true;
    }
    let portless = |address: &str| {
        Url::parse(address).ok().filter(loopback).map(|mut url| {
            url.set_port(None)
                .expect("an http address has a port to drop");
            url
        })
    };
    portless(registered).is_some_and(|registered| portless(given) == Some(registered))
}

/// Register an app, which anyone may do (RFC 7591), as often as one address may try to sign
/// in. A public client is given an id; a confidential one also a secret, shown once. Its
/// name and home page are its own word: the consent page marks it unverified until Riffle
/// has checked it.
#[utoipa::path(
    post,
    path = "/oauth/clients",
    tag = "accounts",
    request_body = ClientRegistration,
    responses(
        (status = 201, body = RegisteredClient),
        (status = 400, body = super::OAuthError, description = "The metadata is not usable."),
    )
)]
pub(crate) async fn register_client(
    State(accounts): State<Accounts>,
    client: Client,
    registration: std::result::Result<Json<ClientRegistration>, JsonRejection>,
) -> std::result::Result<Response, Refusal> {
    accounts.limit_sign_in(&client).await?;
    let Ok(Json(registration)) = registration else {
        return Err(metadata_refused("The body is not JSON client metadata."));
    };
    let registered = registered(registration)?;
    let secret =
        (registered.token_endpoint_auth_method != "none").then(|| secret::generate(CLIENT_SECRET));
    let client_id = secret::generate(CLIENT_ID);
    let mut tx = accounts.inner.db.begin().await?;
    let issued_at = sqlx::query_scalar!(
        "INSERT INTO clients (client_id, secret_sha256, name, uri, redirect_uris) \
         VALUES ($1, $2, $3, $4, $5) RETURNING created_at",
        client_id,
        secret.as_deref().map(secret::digest),
        registered.client_name,
        registered.client_uri,
        &registered.redirect_uris
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let body = RegisteredClient {
        client_id,
        client_id_issued_at: issued_at.unix_timestamp(),
        client_secret_expires_at: secret.as_ref().map(|_| 0),
        client_secret: secret,
        ..registered
    };
    Ok((StatusCode::CREATED, no_store(), Json(body)).into_response())
}

fn metadata_refused(description: &'static str) -> Refusal {
    Refusal::bad("invalid_client_metadata", description)
}

/// What a registration is kept as, with every default filled in, or why it is refused.
fn registered(asked: ClientRegistration) -> std::result::Result<RegisteredClient, Refusal> {
    let addresses = &asked.redirect_uris;
    if addresses.is_empty()
        || addresses.len() > MOST_REDIRECTS
        || !addresses.iter().all(|address| redirect_allowed(address))
    {
        return Err(Refusal::bad(
            "invalid_redirect_uri",
            "Register one to ten addresses: https, http on a loopback address, or a scheme of your own named by a reversed domain, with no fragment.",
        ));
    }
    let name = asked
        .client_name
        .map(|name| shape::label("client_name", &name))
        .transpose()
        .map_err(|_| metadata_refused("A client name is 1 to 100 characters."))?;
    let https = |uri: &String| {
        uri.len() <= LONGEST_ADDRESS && Url::parse(uri).is_ok_and(|url| url.scheme() == "https")
    };
    if !asked.client_uri.as_ref().is_none_or(https) {
        return Err(metadata_refused(
            "A client's home page is an https address.",
        ));
    }
    let method = asked
        .token_endpoint_auth_method
        .unwrap_or_else(|| "client_secret_basic".to_owned());
    if !AUTH_METHODS.contains(&method.as_str()) {
        return Err(metadata_refused(
            "The token endpoint takes none, client_secret_basic, or client_secret_post.",
        ));
    }
    let grant_types = asked
        .grant_types
        .unwrap_or_else(|| vec!["authorization_code".to_owned()]);
    if !grant_types
        .iter()
        .all(|grant| GRANT_TYPES.contains(&grant.as_str()))
        || !grant_types
            .iter()
            .any(|grant| grant == "authorization_code")
    {
        return Err(metadata_refused(
            "The grant types are authorization_code, and refresh_token if the client refreshes.",
        ));
    }
    let response_types = asked
        .response_types
        .unwrap_or_else(|| vec!["code".to_owned()]);
    if response_types != ["code"] {
        return Err(metadata_refused("The only response type is code."));
    }
    Ok(RegisteredClient {
        client_id: String::new(),
        client_secret: None,
        client_id_issued_at: 0,
        client_secret_expires_at: None,
        redirect_uris: asked.redirect_uris,
        client_name: name,
        client_uri: asked.client_uri,
        token_endpoint_auth_method: method,
        grant_types,
        response_types,
    })
}

impl Accounts {
    /// A registered client, or nothing.
    pub(crate) async fn client(&self, client_id: &str) -> Result<Option<Registered>> {
        let mut tx = self.inner.db.begin().await?;
        Ok(sqlx::query_as!(
            Registered,
            "SELECT client_id, secret_sha256, name, uri, redirect_uris, verified FROM clients \
             WHERE client_id = $1",
            client_id
        )
        .fetch_optional(&mut *tx)
        .await?)
    }

    /// The client a request to the token or revocation endpoint comes from, once it has
    /// proved which it is: a public client by naming itself, a confidential one by its
    /// secret, in an `Authorization: Basic` header or in the form, but not both.
    pub(crate) async fn calling_client(
        &self,
        headers: &HeaderMap,
        client_id: Option<&str>,
        client_secret: Option<&str>,
    ) -> std::result::Result<Registered, Refusal> {
        let basic = text(headers, header::AUTHORIZATION.as_str())
            .and_then(|value| value.strip_prefix("Basic "))
            .map(|encoded| basic_credentials(encoded).ok_or_else(Refusal::client))
            .transpose()?;
        let (id, secret) = match (basic, client_id, client_secret) {
            (Some(_), _, Some(_)) => {
                return Err(Refusal::bad(
                    "invalid_request",
                    "A client proves itself one way at a time.",
                ));
            }
            (Some((id, _)), Some(named), None) if id != named => return Err(Refusal::client()),
            (Some((id, secret)), _, None) => (id, Some(secret)),
            (None, Some(id), secret) => (id.to_owned(), secret.map(str::to_owned)),
            (None, None, _) => return Err(Refusal::client()),
        };
        let client = self.client(&id).await?.ok_or_else(Refusal::client)?;
        let proved = match (&client.secret_sha256, secret) {
            (Some(stored), Some(secret)) => *stored == secret::digest(&secret),
            (None, None) => true,
            _ => false,
        };
        if proved {
            Ok(client)
        } else {
            Err(Refusal::client())
        }
    }
}

/// The id and secret in an `Authorization: Basic` header, each form-encoded as RFC 6749,
/// section 2.3.1 asks.
fn basic_credentials(encoded: &str) -> Option<(String, String)> {
    let decoded = String::from_utf8(STANDARD.decode(encoded).ok()?).ok()?;
    let (id, secret) = decoded.split_once(':')?;
    let unescape = |part: &str| {
        form_urlencoded::parse(format!("v={part}").as_bytes())
            .next()
            .map(|(_, value)| value.into_owned())
    };
    Some((unescape(id)?, unescape(secret)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_registers_https_a_loopback_address_or_a_scheme_of_its_own() {
        for allowed in [
            "https://app.example/callback",
            "http://127.0.0.1/callback",
            "http://[::1]:8080/callback",
            "com.example.app:/oauth",
        ] {
            assert!(redirect_allowed(allowed), "{allowed}");
        }
        for refused in [
            "http://app.example/callback",
            "http://localhost/callback",
            "https://app.example/callback#fragment",
            "https://user@app.example/callback",
            "javascript:alert(1)",
            "data:text/html,hello",
            "/relative",
        ] {
            assert!(!redirect_allowed(refused), "{refused}");
        }
    }

    #[test]
    fn an_address_matches_exactly_but_for_a_loopback_port() {
        let registered = "https://app.example/callback";
        assert!(redirect_matches(registered, registered));
        for other in [
            "https://app.example/callback/",
            "https://app.example/callback?next=1",
            "https://app.example:8443/callback",
            "https://APP.example/callback",
        ] {
            assert!(!redirect_matches(registered, other), "{other}");
        }
        assert!(redirect_matches(
            "http://127.0.0.1/callback",
            "http://127.0.0.1:51004/callback"
        ));
        assert!(!redirect_matches(
            "http://127.0.0.1/callback",
            "http://127.0.0.1:51004/elsewhere"
        ));
    }

    #[test]
    fn basic_credentials_are_form_encoded() {
        let encoded = STANDARD.encode("rfgi_a%3Ab:s%2Bcret");
        assert_eq!(
            basic_credentials(&encoded),
            Some(("rfgi_a:b".to_owned(), "s+cret".to_owned()))
        );
        assert_eq!(basic_credentials("not base64!"), None);
    }
}
