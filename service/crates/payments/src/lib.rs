//! The seam money passes through.
//!
//! The service never holds a card number or moves money itself. A payment provider takes
//! the person to its own page, and later tells the service, in a message signed with a
//! secret they share, that a payment was made. The signature covers the time it was made,
//! and a message signed more than [`TOLERANCE`] from now is not read, so a copied message
//! cannot be sent again later. [`Payments`] is what any provider must do for the service; no
//! real provider is built, and [`StandIn`] takes the place of one in tests and in a copy of
//! the service that takes no money.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use riffle_service_kernel::{Result, UserId, secret};
use serde::{Deserialize, Serialize};

/// How far from now a provider's message may say it was signed and still be read: enough
/// for two clocks that differ and a provider's retry, too little for a copied message to be
/// of use later.
pub const TOLERANCE: Duration = Duration::from_secs(300);

/// Whether a time a message says it was signed, in seconds since 1970, is within
/// [`TOLERANCE`] of now, before or after. Every provider checks its messages by this.
pub fn recent(signed_at: u64, now: SystemTime) -> bool {
    let now = now
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_secs();
    now.abs_diff(signed_at) <= TOLERANCE.as_secs()
}

/// A payment to ask a person for: what for, and how much, in the smallest unit of a
/// currency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub user: UserId,
    /// What the payment is for, such as `supporter.monthly`.
    pub plan: String,
    pub amount: u64,
    pub currency: String,
}

/// A payment the provider is waiting on: its id, and where the person pays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Checkout {
    pub checkout_id: String,
    pub url: String,
}

/// What the provider said was paid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paid {
    pub checkout_id: String,
    pub asked: Asked,
}

/// What a payment provider does for the service.
#[async_trait]
pub trait Payments: Send + Sync {
    /// Start a payment and say where the person goes to make it.
    async fn checkout(&self, asked: &Asked) -> Result<Checkout>;

    /// Read a message the provider sent, and the payment it reports, or nothing when the
    /// message is not the provider's own, was signed too long ago, or reports no payment.
    async fn confirmed(&self, message: &[u8], signature: &str) -> Result<Option<Paid>>;
}

/// A provider that takes no money: each checkout waits until a test, holding the stand-in's
/// secret, signs a message saying it was paid. Its signature is `t=<seconds>,v1=<digest>`,
/// the digest being of the secret, the time, and the message.
pub struct StandIn {
    secret: String,
    waiting: Mutex<BTreeMap<String, Asked>>,
}

impl StandIn {
    /// A stand-in that trusts messages signed with this secret.
    pub fn new(secret: &str) -> Self {
        Self {
            secret: secret.to_owned(),
            waiting: Mutex::default(),
        }
    }

    /// The message saying a checkout was paid, and its signature, as the stand-in's provider
    /// would send them now.
    pub fn paid_message(&self, checkout_id: &str) -> (Vec<u8>, String) {
        self.paid_message_at(checkout_id, SystemTime::now())
    }

    /// The same message, signed at another time.
    pub fn paid_message_at(&self, checkout_id: &str, at: SystemTime) -> (Vec<u8>, String) {
        let message = checkout_id.as_bytes().to_vec();
        let seconds = at
            .duration_since(UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_secs();
        let signature = format!("t={seconds},v1={}", self.sign(seconds, &message));
        (message, signature)
    }

    fn sign(&self, seconds: u64, message: &[u8]) -> String {
        let time = format!("\n{seconds}\n");
        secret::digest_of(&[self.secret.as_bytes(), time.as_bytes(), message].concat())
    }
}

#[async_trait]
impl Payments for StandIn {
    async fn checkout(&self, asked: &Asked) -> Result<Checkout> {
        let checkout_id = secret::generate("standin");
        self.waiting
            .lock()
            .expect("no holder panics")
            .insert(checkout_id.clone(), asked.clone());
        let url = format!("https://payments.invalid/checkout/{checkout_id}");
        Ok(Checkout { checkout_id, url })
    }

    async fn confirmed(&self, message: &[u8], signature: &str) -> Result<Option<Paid>> {
        let signed = signature
            .strip_prefix("t=")
            .and_then(|rest| rest.split_once(",v1="))
            .and_then(|(seconds, digest)| Some((seconds.parse().ok()?, digest)));
        let Some((seconds, digest)) = signed else {
            return Ok(None);
        };
        if !recent(seconds, SystemTime::now()) || self.sign(seconds, message) != digest {
            return Ok(None);
        }
        let checkout_id = String::from_utf8_lossy(message).into_owned();
        let asked = self
            .waiting
            .lock()
            .expect("no holder panics")
            .remove(&checkout_id);
        Ok(asked.map(|asked| Paid { checkout_id, asked }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked() -> Asked {
        Asked {
            user: UserId::new(),
            plan: "supporter.monthly".to_owned(),
            amount: 300,
            currency: "USD".to_owned(),
        }
    }

    #[tokio::test]
    async fn a_checkout_is_paid_once_by_a_message_the_provider_signed() {
        let provider = StandIn::new("shared");
        let asked = asked();
        let checkout = provider.checkout(&asked).await.unwrap();
        let (message, signature) = provider.paid_message(&checkout.checkout_id);
        let paid = provider.confirmed(&message, &signature).await.unwrap();
        assert_eq!(paid.map(|paid| paid.asked), Some(asked));
        assert_eq!(
            provider.confirmed(&message, &signature).await.unwrap(),
            None,
            "paid once"
        );
    }

    #[tokio::test]
    async fn a_message_signed_too_long_ago_or_with_its_time_changed_pays_nothing() {
        let provider = StandIn::new("shared");
        let checkout = provider.checkout(&asked()).await.unwrap();
        let old = SystemTime::now() - TOLERANCE - Duration::from_secs(1);
        let (message, signature) = provider.paid_message_at(&checkout.checkout_id, old);
        assert_eq!(
            provider.confirmed(&message, &signature).await.unwrap(),
            None
        );

        let (message, signature) = provider.paid_message(&checkout.checkout_id);
        let moved = signature.replacen("t=", "t=1", 1);
        assert_eq!(provider.confirmed(&message, &moved).await.unwrap(), None);
        assert!(
            provider
                .confirmed(&message, &signature)
                .await
                .unwrap()
                .is_some(),
            "the untouched message still pays"
        );
    }

    #[test]
    fn a_time_is_recent_within_the_tolerance_either_side_of_now() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000_000);
        let most = TOLERANCE.as_secs();
        assert!(recent(1_000_000 - most, now));
        assert!(recent(1_000_000 + most, now));
        assert!(!recent(1_000_000 - most - 1, now));
        assert!(!recent(1_000_000 + most + 1, now));
    }

    #[tokio::test]
    async fn a_message_not_signed_by_the_provider_pays_nothing() {
        let provider = StandIn::new("shared");
        let checkout = provider.checkout(&asked()).await.unwrap();
        let forged = StandIn::new("guessed").paid_message(&checkout.checkout_id);
        assert_eq!(
            provider.confirmed(&forged.0, &forged.1).await.unwrap(),
            None
        );
    }
}
