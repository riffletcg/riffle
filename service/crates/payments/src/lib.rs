//! The seam money passes through.
//!
//! The service never holds a card number or moves money itself. A payment provider takes
//! the person to its own page, and later tells the service, in a message signed with a
//! secret they share, that a payment was made. [`Payments`] is what any provider must do
//! for the service; no real provider is built, and [`StandIn`] takes the place of one in
//! tests and in a copy of the service that takes no money.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use riffle_service_kernel::{Result, UserId, secret};
use serde::{Deserialize, Serialize};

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
    /// message is not the provider's own or reports no payment.
    async fn confirmed(&self, message: &[u8], signature: &str) -> Result<Option<Paid>>;
}

/// A provider that takes no money: each checkout waits until a test, holding the stand-in's
/// secret, signs a message saying it was paid.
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
    /// would send them.
    pub fn paid_message(&self, checkout_id: &str) -> (Vec<u8>, String) {
        let message = checkout_id.as_bytes().to_vec();
        let signature = self.sign(&message);
        (message, signature)
    }

    fn sign(&self, message: &[u8]) -> String {
        secret::digest_of(&[self.secret.as_bytes(), b"\n", message].concat())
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
        if self.sign(message) != signature {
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
