//! Sending an email.
//!
//! The service sends few kinds of mail: a link to sign in with, and the notices a user asked
//! for. Every one goes through [`Mailer`], so the provider is a matter of configuration and a
//! test can see exactly what would have been sent without sending anything. A copy with no
//! provider configured sends nothing: [`Off`] refuses every message, and what would send one
//! asks [`Mailer::sends`] first, so it can refuse cleanly before it starts.

#![forbid(unsafe_code)]

use std::sync::Mutex;

use async_trait::async_trait;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use riffle_service_kernel::Problem;

/// One email, in plain text.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// The address it goes to.
    pub to: String,
    /// The subject line.
    pub subject: String,
    /// The body, in plain text.
    pub text: String,
}

/// Something that sends email.
#[async_trait]
pub trait Mailer: Send + Sync {
    /// Send one message, or say why it could not be sent.
    async fn send(&self, message: Message) -> Result<(), Problem>;

    /// Whether this sender sends anything at all.
    fn sends(&self) -> bool {
        true
    }
}

/// What a copy with no mail provider has: it sends nothing, and refuses every message.
#[derive(Debug, Default)]
pub struct Off;

/// The refusal of a message while no mail provider is configured.
pub fn off() -> Problem {
    Problem::unavailable(
        "mail.off",
        "Riffle sends no email yet. Sign in with a passkey.",
    )
}

#[async_trait]
impl Mailer for Off {
    async fn send(&self, _message: Message) -> Result<(), Problem> {
        Err(off())
    }

    fn sends(&self) -> bool {
        false
    }
}

/// Keeps every message and sends none: what a test reads.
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

    /// A sender through Amazon SES's SMTP interface in an AWS region, such as `eu-west-1`,
    /// over TLS on port 465, with the SMTP credentials SES issues and the mailbox messages
    /// come from, which SES must have verified.
    pub fn amazon_ses(
        region: &str,
        username: &str,
        password: &str,
        from: &str,
    ) -> Result<Self, String> {
        let region_shaped = !region.is_empty()
            && region.chars().all(|letter| {
                letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-'
            });
        if !region_shaped {
            return Err(format!("{region} is not an AWS region"));
        }
        let host = format!("email-smtp.{region}.amazonaws.com");
        let transport = AsyncSmtpTransport::<Tokio1Executor>::relay(&host)
            .map_err(|error| format!("Amazon SES at {host} is not usable: {error}"))?
            .credentials(Credentials::new(username.to_owned(), password.to_owned()))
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
        let smtp = Smtp::new("smtp://localhost:2525", "Riffle <no-reply@riffle.gg>").unwrap();
        let message = Message {
            to: "player@example.com".to_owned(),
            subject: "Your sign-in link".to_owned(),
            text: "Open the link.".to_owned(),
        };
        let composed = String::from_utf8(smtp.compose(message).unwrap().formatted()).unwrap();
        assert!(composed.contains("From: Riffle <no-reply@riffle.gg>"));
        assert!(composed.contains("To: player@example.com"));
        assert!(composed.contains("Subject: Your sign-in link"));
    }

    #[test]
    fn amazon_ses_is_reached_in_a_region_and_nowhere_else() {
        let from = "Riffle <no-reply@riffle.gg>";
        assert!(Smtp::amazon_ses("eu-west-1", "user", "password", from).is_ok());
        for region in ["", "eu-west-1.evil.example", "EU WEST"] {
            assert!(
                Smtp::amazon_ses(region, "user", "password", from).is_err(),
                "{region}"
            );
        }
    }

    #[tokio::test]
    async fn no_provider_sends_nothing_and_says_so() {
        let message = Message {
            to: "player@example.com".to_owned(),
            subject: "Your sign-in link".to_owned(),
            text: "Open the link.".to_owned(),
        };
        assert!(!Off.sends());
        let refused = Off.send(message).await.unwrap_err();
        assert_eq!(refused.code, "mail.off");
    }
}
