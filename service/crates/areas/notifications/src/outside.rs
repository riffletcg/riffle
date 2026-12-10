//! The channels that leave Riffle: push to a browser and a webhook to a user's own server.
//!
//! Both send to an address a user chose, so both go through the service's egress guard,
//! which calls only public addresses; this area reads nothing of the answer but its status.
//!
//! Each webhook delivery is signed with the subscription's secret over the time and the
//! body, so the receiver can tell it is Riffle's and is fresh.

use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use p256::SecretKey;
use reqwest::header::{AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, HeaderMap, HeaderValue};
use riffle_service_egress::{Egress, Names, public_https};
use riffle_service_kernel::db::{self, Settings};
use riffle_service_kernel::{Database, Problem, Result, secret};
use sha2::Sha256;
use time::OffsetDateTime;
use tokio::sync::OnceCell;
use url::Url;

use crate::AREA;
use crate::push::{self, Subscription};

/// What carries a notice out: [`Web`] in a running service, and a double that records in
/// tests.
#[async_trait]
pub trait Outside: Send + Sync {
    /// Send a push notice to a device. The token is what the device subscribed with: for a
    /// browser, its Web Push subscription in the JSON form a browser gives.
    async fn push(&self, token: &str, kind: &str, summary: &str) -> Result<()>;
    /// Send a signed body to a webhook. The carrier must refuse an address that resolves to
    /// a private network, which only it can know.
    async fn post(&self, url: &Url, signature: &str, body: &str) -> Result<()>;
}

/// The header a webhook's signature travels in.
pub const SIGNATURE_HEADER: &str = "riffle-signature";

/// The longest endpoint a subscription may give, a webhook's address or a push subscription.
pub const ENDPOINT_MOST: usize = 1024;

/// The longest body a webhook delivery may carry.
pub const BODY_MOST: usize = 64 * 1024;

/// The code of a refusal that means the endpoint will never take anything again, such as a
/// push service's answer for a browser that unsubscribed. Its subscription is removed.
pub const GONE: &str = "notifications.endpoint_gone";

/// The refusal a carrier gives for an endpoint that is gone for good.
pub fn gone() -> Problem {
    Problem::invalid(GONE, "The endpoint no longer takes notices.")
}

/// A webhook's address, if it is one the service may send to.
pub fn webhook_address(address: &str) -> Result<Url> {
    public_https(address).ok_or_else(|| {
        Problem::invalid(
            "notifications.webhook_refused",
            "A webhook must be a public HTTPS address.",
        )
    })
}

/// The signature of one delivery: the time, and a keyed digest of the time and the body.
pub fn sign(webhook_secret: &str, at: i64, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(webhook_secret.as_bytes())
        .expect("a key of any length is a key");
    mac.update(format!("{at}.{body}").as_bytes());
    format!("t={at},v1={}", secret::hex(&mac.finalize().into_bytes()))
}

/// Post a body to a public address, and say whether it was taken. A push service's answer
/// that the browser is gone is [`gone`].
async fn deliver(egress: &Egress, url: &Url, headers: HeaderMap, body: Vec<u8>) -> Result<()> {
    if body.len() > BODY_MOST {
        return Err(Problem::invalid(
            "notifications.body_too_large",
            "The notice is too large to send.",
        ));
    }
    match egress.post(url, headers, body).await? {
        200..=299 => Ok(()),
        404 | 410 => Err(gone()),
        status => Err(Problem::unavailable(
            "notifications.endpoint_unreachable",
            "The endpoint did not take the notice.",
        )
        .with("status", status)),
    }
}

/// The carrier a running service uses: Web Push to browsers, signed with a key the service
/// makes and keeps itself, and webhooks, both through the egress guard.
pub struct Web {
    egress: Egress,
    /// Where a push service may write to about this sender, sent with every push.
    contact: String,
    database: Database,
    key: OnceCell<SecretKey>,
}

impl Web {
    /// The carrier, keeping its push key in the notifications area's database. The contact
    /// is the service's own address, or a `mailto:` one.
    pub fn new(database: &Settings, contact: &str) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let database =
            Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            egress: Egress::new(Names::System, "Riffle notifications (https://riffle.gg)")?,
            contact: contact.to_owned(),
            database,
            key: OnceCell::new(),
        })
    }
}

#[async_trait]
impl Outside for Web {
    async fn push(&self, token: &str, kind: &str, summary: &str) -> Result<()> {
        let subscription = Subscription::read(token)?;
        let signer = self
            .key
            .get_or_try_init(|| push::key(&self.database))
            .await?;
        let message = serde_json::json!({ "kind": kind, "summary": summary }).to_string();
        let sealed = push::seal(
            &subscription,
            message.as_bytes(),
            signer,
            &self.contact,
            OffsetDateTime::now_utc().unix_timestamp(),
        )?;
        let mut headers = HeaderMap::new();
        let value = |text: &str| HeaderValue::from_str(text).map_err(Problem::internal);
        headers.insert(AUTHORIZATION, value(&sealed.authorization)?);
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static("aes128gcm"));
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        headers.insert("ttl", HeaderValue::from(push::TIME_TO_LIVE));
        deliver(&self.egress, &subscription.endpoint, headers, sealed.body).await
    }

    async fn post(&self, url: &Url, signature: &str, body: &str) -> Result<()> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            SIGNATURE_HEADER,
            HeaderValue::from_str(signature).map_err(Problem::internal)?,
        );
        deliver(&self.egress, url, headers, body.as_bytes().to_vec()).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn a_webhook_is_a_public_name_over_tls_on_the_standard_port() {
        assert!(webhook_address("https://hooks.example.com/riffle").is_ok());
        for refused in [
            "http://hooks.example.com/",
            "https://127.0.0.1/",
            "https://10.0.0.8/",
            "https://169.254.169.254/",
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

    #[tokio::test]
    async fn a_notice_too_large_is_refused_before_any_call() {
        let egress = Egress::new(Names::Fixed(HashMap::new()), "Riffle tests").unwrap();
        let url: Url = "https://hooks.example.com/riffle".parse().unwrap();
        let large = deliver(&egress, &url, HeaderMap::new(), vec![b'a'; BODY_MOST + 1])
            .await
            .unwrap_err();
        assert_eq!(large.code, "notifications.body_too_large");
    }
}
