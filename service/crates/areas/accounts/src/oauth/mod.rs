//! Delegated access: apps outside Riffle acting for a user, under OAuth 2.1 with PKCE.
//!
//! Each rule of the specifications, and where it is kept:
//! - An app registers itself (RFC 7591), as a public client that proves itself by PKCE
//!   alone, or as a confidential one with a secret ([`clients`]).
//! - The website shows the app's request to the user in plain words and sends their answer
//!   ([`authorize`]). The only flow is the authorization code with PKCE by S256 (RFC 7636).
//!   The redirect address must be one the app registered, compared exactly but for the port
//!   of a loopback address (RFC 9700, section 2.1; RFC 8252, section 7.3), and the answer
//!   names the issuer (RFC 9207).
//! - An authorization code lives a minute and works once; presenting it again ends the
//!   session it was traded for ([`token`]).
//! - Tokens are stored as digests, expire, and are bound to one resource (RFC 8707), and are
//!   refused anywhere else. Refresh tokens rotate, and the reuse of one ends its session
//!   (RFC 9700, section 4.14). An app revokes its own tokens (RFC 7009); a user revokes a
//!   whole grant ([`grants`]).
//! - The authorization server and each resource describe themselves at their well-known
//!   addresses (RFC 8414; RFC 9728) ([`metadata`]).
//!
//! There is no implicit flow and no password grant.

pub(crate) mod authorize;
pub(crate) mod clients;
pub(crate) mod grants;
pub(crate) mod metadata;
pub(crate) mod token;

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use riffle_service_kernel::Problem;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;

/// The code challenge a client sends for a code verifier, by the method S256: the verifier's
/// SHA-256 digest in base64url without padding (RFC 7636, section 4.2).
pub fn s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Whether text is made only of the characters a code verifier may hold, and is as long as
/// one may be (RFC 7636, section 4.1).
fn verifier_well_formed(verifier: &str) -> bool {
    (43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
}

/// Whether text is what S256 makes of a verifier: 32 bytes in base64url without padding.
fn challenge_well_formed(challenge: &str) -> bool {
    challenge.len() == 43
        && URL_SAFE_NO_PAD
            .decode(challenge)
            .is_ok_and(|bytes| bytes.len() == 32)
}

/// A refusal as OAuth's endpoints write one (RFC 6749, section 5.2; RFC 7591, section
/// 3.2.2): a code from the specifications, and a sentence for the app's developer.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OAuthError {
    /// Such as `invalid_grant` or `invalid_redirect_uri`.
    pub error: String,
    /// What was wrong, in a sentence for the app's developer.
    pub error_description: String,
}

/// Why an OAuth endpoint refused a request, or the failure that stopped it.
#[derive(Debug)]
pub(crate) enum Refusal {
    Refused {
        status: StatusCode,
        error: &'static str,
        description: &'static str,
    },
    Failed(Problem),
}

impl Refusal {
    /// A request the specification says is refused with this code.
    fn bad(error: &'static str, description: &'static str) -> Self {
        Self::Refused {
            status: StatusCode::BAD_REQUEST,
            error,
            description,
        }
    }

    /// A client that did not prove which it is.
    fn client() -> Self {
        Self::Refused {
            status: StatusCode::UNAUTHORIZED,
            error: "invalid_client",
            description: "The client is unknown, or did not prove itself as it registered to.",
        }
    }
}

impl From<Problem> for Refusal {
    fn from(problem: Problem) -> Self {
        Self::Failed(problem)
    }
}

impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        Self::Failed(error.into())
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        match self {
            Self::Refused {
                status,
                error,
                description,
            } => {
                let body = OAuthError {
                    error: error.to_owned(),
                    error_description: description.to_owned(),
                };
                let mut response = (status, no_store(), Json(body)).into_response();
                if status == StatusCode::UNAUTHORIZED {
                    response.headers_mut().insert(
                        header::WWW_AUTHENTICATE,
                        HeaderValue::from_static("Basic realm=\"riffle\""),
                    );
                }
                response
            }
            Self::Failed(problem) => problem.into_response(),
        }
    }
}

/// The header that keeps a response holding a secret out of every cache.
fn no_store() -> [(header::HeaderName, HeaderValue); 1] {
    [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s256_matches_the_example_in_rfc_7636() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            s256(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(verifier_well_formed(verifier));
        assert!(challenge_well_formed(&s256(verifier)));
    }

    #[test]
    fn a_verifier_is_43_to_128_unreserved_characters() {
        assert!(!verifier_well_formed(&"a".repeat(42)));
        assert!(verifier_well_formed(&"a".repeat(128)));
        assert!(!verifier_well_formed(&"a".repeat(129)));
        assert!(!verifier_well_formed(&format!("{}+", "a".repeat(42))));
        assert!(!challenge_well_formed("plain-text-is-not-a-challenge"));
    }
}
