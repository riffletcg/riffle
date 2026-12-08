//! Web Push: a notice sent to a browser through its push service, needing no account with
//! any provider.
//!
//! A browser that subscribes hands over its push service's address and two keys. Each
//! message is encrypted to those keys (RFC 8291, in the `aes128gcm` coding of RFC 8188), so
//! the push service carries it without reading it, and each request is signed with the
//! service's own key (VAPID, RFC 8292), which the browser was given when it subscribed. The
//! service makes that key itself, the first time one is needed, and keeps it in its database
//! so that every copy signs with the same one.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::{PublicKey, SecretKey};
use riffle_service_egress::public_https;
use riffle_service_kernel::{Database, Problem, Result};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use url::Url;

/// The record size written into each message's header. A message is one record, so this
/// only has to exceed it.
const RECORD_SIZE: u32 = 4096;

/// The most a message's plain text may be: one record, less the tag and the delimiter, and
/// within the 4096 bytes every push service accepts once the header is added.
pub const PLAINTEXT_MOST: usize = 3993;

/// How long a push service keeps a message for a browser that is offline, in seconds.
pub const TIME_TO_LIVE: u32 = 86_400;

/// A browser's subscription, in the form `PushSubscription.toJSON()` gives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subscription {
    /// The push service's address for this browser.
    pub endpoint: Url,
    /// The browser's keys.
    pub keys: Keys,
}

/// A subscription's keys, in unpadded base64url. Their fields are in alphabetical order so
/// that the stored form matches what most JSON writers produce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keys {
    /// The secret the browser shares with the service, 16 bytes.
    pub auth: String,
    /// The browser's public key, an uncompressed P-256 point.
    pub p256dh: String,
}

fn refused() -> Problem {
    Problem::invalid(
        "notifications.push_refused",
        "A push subscription must name a public HTTPS push service and carry its keys.",
    )
}

impl Subscription {
    /// Read a subscription a client sent as text, and check it can be sent to. Anything that
    /// is not JSON is a native token, which no carrier takes yet.
    pub fn read(text: &str) -> Result<Self> {
        let unavailable = || {
            Problem::invalid(
                "notifications.channel_unavailable",
                "This channel is not available yet.",
            )
        };
        let value: serde_json::Value = serde_json::from_str(text).map_err(|_| unavailable())?;
        let subscription: Self = serde_json::from_value(value).map_err(|_| refused())?;
        public_https(subscription.endpoint.as_str()).ok_or_else(refused)?;
        subscription.receiver()?;
        Ok(subscription)
    }

    /// The subscription as the text it is stored and carried as.
    pub fn text(&self) -> String {
        serde_json::to_string(self).expect("a subscription is plain data")
    }

    fn receiver(&self) -> Result<(PublicKey, [u8; 16])> {
        let decode = |text: &str| URL_SAFE_NO_PAD.decode(text).map_err(|_| refused());
        let public =
            PublicKey::from_sec1_bytes(&decode(&self.keys.p256dh)?).map_err(|_| refused())?;
        let auth = decode(&self.keys.auth)?.try_into().map_err(|_| refused())?;
        Ok((public, auth))
    }
}

/// A message encrypted to a browser, with the headers its request needs.
pub struct Sealed {
    /// The request's body: the coding's header, then the one encrypted record.
    pub body: Vec<u8>,
    /// The `Authorization` header that signs the request with the service's key.
    pub authorization: String,
}

/// Encrypt a message to a subscription and sign the request that carries it. The contact
/// is an address the push service may write to about this sender.
pub fn seal(
    subscription: &Subscription,
    plaintext: &[u8],
    signer: &SecretKey,
    contact: &str,
    now: i64,
) -> Result<Sealed> {
    if plaintext.len() > PLAINTEXT_MOST {
        return Err(Problem::internal(
            "a push message is longer than one record",
        ));
    }
    let (receiver, auth) = subscription.receiver()?;
    let ephemeral = random_key();
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).expect("the operating system gives randomness");
    Ok(Sealed {
        body: encrypt(&receiver, &auth, plaintext, &ephemeral, salt),
        authorization: vapid(&subscription.endpoint, signer, contact, now),
    })
}

/// A new P-256 key.
pub fn random_key() -> SecretKey {
    loop {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the operating system gives randomness");
        // A key must be below the curve's order, which all but a vanishing share of draws are.
        if let Ok(key) = SecretKey::from_slice(&bytes) {
            return key;
        }
    }
}

/// A public key as the browser and the push service read it: an uncompressed point in
/// unpadded base64url.
pub fn encoded(key: &PublicKey) -> String {
    URL_SAFE_NO_PAD.encode(key.to_sec1_bytes())
}

fn expand(prk: &Hkdf<Sha256>, info: &[u8], out: &mut [u8]) {
    prk.expand(info, out)
        .expect("the lengths asked for are within what HKDF gives");
}

/// Encrypt one message as RFC 8291 says, with the sender's one-time key and salt given.
fn encrypt(
    receiver: &PublicKey,
    auth: &[u8; 16],
    plaintext: &[u8],
    sender: &SecretKey,
    salt: [u8; 16],
) -> Vec<u8> {
    let (receiver_bytes, sender_bytes) = (
        receiver.to_sec1_bytes(),
        sender.public_key().to_sec1_bytes(),
    );
    let shared = sender.diffie_hellman(receiver);

    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(&receiver_bytes);
    key_info.extend_from_slice(&sender_bytes);
    let mut ikm = [0u8; 32];
    expand(
        &Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes()),
        &key_info,
        &mut ikm,
    );
    let prk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    expand(&prk, b"Content-Encoding: aes128gcm\0", &mut cek);
    expand(&prk, b"Content-Encoding: nonce\0", &mut nonce);

    // The one record ends with the delimiter that marks it the last, and carries no padding.
    let mut padded = plaintext.to_vec();
    padded.push(2);
    let ciphertext = Aes128Gcm::new_from_slice(&cek)
        .expect("the key is 16 bytes")
        .encrypt(&Nonce::from(nonce), padded.as_slice())
        .expect("one record is within what AES-GCM encrypts");

    let mut body = salt.to_vec();
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(u8::try_from(sender_bytes.len()).expect("a point is 65 bytes"));
    body.extend_from_slice(&sender_bytes);
    body.extend_from_slice(&ciphertext);
    body
}

/// The `Authorization` header of RFC 8292: a token for the push service's origin, valid
/// for twelve hours and signed with the service's key, and the key itself.
fn vapid(endpoint: &Url, signer: &SecretKey, contact: &str, now: i64) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = serde_json::json!({
        "aud": endpoint.origin().ascii_serialization(),
        "exp": now + 12 * 3600,
        "sub": contact,
    });
    let signed = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims.to_string()));
    let signature: Signature = SigningKey::from(signer).sign(signed.as_bytes());
    format!(
        "vapid t={signed}.{}, k={}",
        URL_SAFE_NO_PAD.encode(signature.to_bytes()),
        encoded(&signer.public_key())
    )
}

/// The service's push key, made and stored the first time it is asked for. Two copies that
/// make one at the same moment both end up with the one stored first.
pub async fn key(database: &Database) -> Result<SecretKey> {
    let made = random_key().to_bytes();
    let mut tx = database.begin().await?;
    sqlx::query!(
        "INSERT INTO push_key (private_key) VALUES ($1) ON CONFLICT DO NOTHING",
        made.as_slice()
    )
    .execute(&mut *tx)
    .await?;
    let stored = sqlx::query_scalar!("SELECT private_key FROM push_key")
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    SecretKey::from_slice(&stored).map_err(Problem::internal)
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::VerifyingKey;
    use p256::ecdsa::signature::Verifier;

    use super::*;

    fn decoded(text: &str) -> Vec<u8> {
        URL_SAFE_NO_PAD.decode(text).unwrap()
    }

    #[test]
    fn a_message_is_encrypted_as_rfc_8291s_example_is() {
        let receiver = PublicKey::from_sec1_bytes(&decoded(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        ))
        .unwrap();
        let sender =
            SecretKey::from_slice(&decoded("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw")).unwrap();
        let auth = decoded("BTBZMqHH6r4Tts7J_aSIgg").try_into().unwrap();
        let salt = decoded("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let body = encrypt(
            &receiver,
            &auth,
            b"When I grow up, I want to be a watermelon",
            &sender,
            salt,
        );
        assert_eq!(
            URL_SAFE_NO_PAD.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml\
             mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT\
             pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn a_request_is_signed_for_the_push_services_origin_with_the_services_key() {
        let signer = random_key();
        let endpoint: Url = "https://push.example.com/send/abc".parse().unwrap();
        let header = vapid(&endpoint, &signer, "https://riffle.test", 1_800_000_000);
        let (token, key) = header
            .strip_prefix("vapid t=")
            .and_then(|rest| rest.split_once(", k="))
            .unwrap();
        assert_eq!(key, encoded(&signer.public_key()));
        let (signed, signature) = token.rsplit_once('.').unwrap();
        let signature = Signature::from_slice(&decoded(signature)).unwrap();
        VerifyingKey::from(&SigningKey::from(&signer))
            .verify(signed.as_bytes(), &signature)
            .expect("the token verifies with the service's key");
        let claims: serde_json::Value =
            serde_json::from_slice(&decoded(signed.split('.').nth(1).unwrap())).unwrap();
        assert_eq!(
            claims,
            serde_json::json!({
                "aud": "https://push.example.com",
                "exp": 1_800_043_200,
                "sub": "https://riffle.test",
            })
        );
    }

    #[test]
    fn a_subscription_is_read_checked_and_kept_in_one_form() {
        let text = r#"{"expirationTime":null,"keys":{"p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4","auth":"BTBZMqHH6r4Tts7J_aSIgg"},"endpoint":"https://push.example.com/abc"}"#;
        let subscription = Subscription::read(text).unwrap();
        assert_eq!(
            subscription.text(),
            r#"{"endpoint":"https://push.example.com/abc","keys":{"auth":"BTBZMqHH6r4Tts7J_aSIgg","p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"}}"#
        );
        assert_eq!(
            Subscription::read("device-token").unwrap_err().code,
            "notifications.channel_unavailable"
        );
        for refused in [
            text.replace("https://push.example.com", "https://10.1.2.3"),
            text.replace("BTBZMqHH6r4Tts7J_aSIgg", "c2hvcnQ"),
            text.replace("\"BCVxsr7N", "\"ACVxsr7N"),
            r#"{"endpoint":"https://push.example.com/abc"}"#.to_owned(),
        ] {
            assert_eq!(
                Subscription::read(&refused).unwrap_err().code,
                "notifications.push_refused",
                "{refused}"
            );
        }
    }

    #[test]
    fn a_sealed_message_is_one_record_with_the_senders_one_time_key() {
        let subscription = Subscription::read(
            r#"{"endpoint":"https://push.example.com/abc","keys":{"auth":"BTBZMqHH6r4Tts7J_aSIgg","p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"}}"#,
        )
        .unwrap();
        let signer = random_key();
        let sealed = seal(&subscription, b"{}", &signer, "https://riffle.test", 0).unwrap();
        // The salt, the record size, the key's length, the key, and the record with its tag.
        assert_eq!(sealed.body.len(), 16 + 4 + 1 + 65 + 2 + 1 + 16);
        assert_eq!(sealed.body[16..20], RECORD_SIZE.to_be_bytes());
        let again = seal(&subscription, b"{}", &signer, "https://riffle.test", 0).unwrap();
        assert_ne!(
            sealed.body, again.body,
            "each message has its own salt and key"
        );
        assert!(
            seal(&subscription, &[b'a'; PLAINTEXT_MOST + 1], &signer, "", 0).is_err(),
            "a message longer than one record is refused"
        );
    }
}
