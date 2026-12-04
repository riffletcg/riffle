//! The channels that leave Riffle: push to a device and a webhook to a user's own server.
//!
//! A webhook's address is a user's to choose, so it is held to rules before anything is
//! sent there: TLS, the standard port, a public name and never a number, so that the
//! service cannot be pointed at a machine on its own network. Each delivery is signed with
//! the subscription's secret over the time and the body, so the receiver can tell it is
//! Riffle's and is fresh.

use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use riffle_service_kernel::{Problem, Result, secret};
use sha2::Sha256;
use url::{Host, Url};

/// What carries a notice out. The service has no carrier of its own yet: one is wired where
/// a push provider or an HTTP client is configured, and a double records in tests.
#[async_trait]
pub trait Outside: Send + Sync {
    /// Send a push notice to a device's token.
    async fn push(&self, token: &str, kind: &str, summary: &str) -> Result<()>;
    /// Send a signed body to a webhook. The carrier must refuse an address that resolves to
    /// a private network, which only it can know.
    async fn post(&self, url: &Url, signature: &str, body: &str) -> Result<()>;
}

/// The header a webhook's signature travels in.
pub const SIGNATURE_HEADER: &str = "riffle-signature";

/// A webhook's address, if it is one the service may send to.
pub fn webhook_address(address: &str) -> Result<Url> {
    let refused = || {
        Problem::invalid(
            "notifications.webhook_refused",
            "A webhook must be a public HTTPS address.",
        )
    };
    let url = Url::parse(address).map_err(|_| refused())?;
    let public_name = match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.to_ascii_lowercase();
            name.contains('.')
                && !["localhost", ".local", ".internal", ".lan"]
                    .iter()
                    .any(|end| name.ends_with(end))
        }
        _ => false,
    };
    let plain = url.username().is_empty() && url.password().is_none() && url.port().is_none();
    if url.scheme() == "https" && public_name && plain {
        Ok(url)
    } else {
        Err(refused())
    }
}

/// The signature of one delivery: the time, and a keyed digest of the time and the body.
pub fn sign(webhook_secret: &str, at: i64, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(webhook_secret.as_bytes())
        .expect("a key of any length is a key");
    mac.update(format!("{at}.{body}").as_bytes());
    format!("t={at},v1={}", secret::hex(&mac.finalize().into_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webhook_is_a_public_name_over_tls_on_the_standard_port() {
        assert!(webhook_address("https://hooks.example.com/riffle").is_ok());
        for refused in [
            "http://hooks.example.com/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://localhost/",
            "https://printer.local/",
            "https://db.internal/",
            "https://hooks.example.com:8443/",
            "https://user:pass@hooks.example.com/",
            "not an address",
        ] {
            let problem = webhook_address(refused).unwrap_err();
            assert_eq!(problem.code, "notifications.webhook_refused", "{refused}");
        }
    }

    #[test]
    fn a_signature_changes_with_the_secret_the_time_and_the_body() {
        let signature = sign("whsec_a", 1_800_000_000, "{}");
        assert!(signature.starts_with("t=1800000000,v1="));
        assert_eq!(signature, sign("whsec_a", 1_800_000_000, "{}"));
        for other in [
            sign("whsec_b", 1_800_000_000, "{}"),
            sign("whsec_a", 1_800_000_001, "{}"),
            sign("whsec_a", 1_800_000_000, "[]"),
        ] {
            assert_ne!(signature, other);
        }
    }
}
