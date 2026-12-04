//! Sending an email.
//!
//! The service sends few kinds of mail: a link to sign in with, and the notices a user asked
//! for. Every one goes through [`Mailer`], so the provider is a matter of configuration and a
//! test can see exactly what would have been sent without sending anything.

#![forbid(unsafe_code)]

use std::sync::Mutex;

use async_trait::async_trait;
use lettre::message::Mailbox;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use riffle_service_kernel::Problem;

/// One email, in plain text.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// Something that sends email.
#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, message: Message) -> Result<(), Problem>;
}

/// Keeps every message and sends none: what a test reads, and what a copy of the service
/// with no mail provider configured falls back to.
#[derive(Debug, Default)]
pub struct Recorder {
    sent: Mutex<Vec<Message>>,
}

impl Recorder {
    /// Every message recorded so far, oldest first.
    pub fn sent(&self) -> Vec<Message> {
        self.sent
            .lock()
            .expect("no test panics while recording mail")
            .clone()
    }

    /// The newest message addressed to someone.
    pub fn last_to(&self, address: &str) -> Option<Message> {
        self.sent()
            .into_iter()
            .rev()
            .find(|message| message.to == address)
    }
}

#[async_trait]
impl Mailer for Recorder {
    async fn send(&self, message: Message) -> Result<(), Problem> {
        self.sent
            .lock()
            .expect("no test panics while recording mail")
            .push(message);
        Ok(())
    }
}

/// Writes each message to the log and sends none, for a copy of the service on a developer's
/// own machine, where the sign-in link is read from the terminal.
#[derive(Debug, Default)]
pub struct Logged;

#[async_trait]
impl Mailer for Logged {
    async fn send(&self, message: Message) -> Result<(), Problem> {
        tracing::info!(to = %message.to, subject = %message.subject, text = %message.text, "mail not sent");
        Ok(())
    }
}

/// Sends through any provider that speaks SMTP.
pub struct Smtp {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl Smtp {
    /// A sender for a provider's address, such as `smtps://user:password@smtp.example.com`,
    /// and the mailbox messages come from.
    pub fn new(url: &str, from: &str) -> Result<Self, String> {
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
            .map_err(|error| format!("the mail provider's address is not usable: {error}"))?
            .build();
        let from = from
            .parse()
            .map_err(|error| format!("the sender is not a mailbox: {error}"))?;
        Ok(Self { transport, from })
    }

    fn compose(&self, message: Message) -> Result<lettre::Message, Problem> {
        let to: Mailbox = message.to.parse().map_err(|_| {
            Problem::invalid("mail.address_invalid", "This is not an email address.")
        })?;
        lettre::Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(message.subject)
            .body(message.text)
            .map_err(Problem::internal)
    }
}

#[async_trait]
impl Mailer for Smtp {
    async fn send(&self, message: Message) -> Result<(), Problem> {
        let composed = self.compose(message)?;
        self.transport
            .send(composed)
            .await
            .map_err(Problem::internal)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_composed_with_its_sender_recipient_and_subject() {
        let smtp = Smtp::new("smtp://localhost:2525", "Riffle <no-reply@riffletcg.gg>").unwrap();
        let message = Message {
            to: "player@example.com".to_owned(),
            subject: "Your sign-in link".to_owned(),
            text: "Open the link.".to_owned(),
        };
        let composed = String::from_utf8(smtp.compose(message).unwrap().formatted()).unwrap();
        assert!(composed.contains("From: Riffle <no-reply@riffletcg.gg>"));
        assert!(composed.contains("To: player@example.com"));
        assert!(composed.contains("Subject: Your sign-in link"));
    }
}
