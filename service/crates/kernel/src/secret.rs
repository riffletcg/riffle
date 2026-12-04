//! Secrets the service hands out and later recognises: session tokens, sign-in links, and
//! personal tokens. Each is random, and only its digest is stored.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

/// A new secret with the given prefix, which says what kind it is to whoever finds one.
pub fn generate(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system gives randomness");
    format!("{prefix}_{}", URL_SAFE_NO_PAD.encode(bytes))
}

/// The digest a secret is stored and looked up by. The secrets are random and long, so a
/// plain hash is enough: there is nothing to guess.
pub fn digest(secret: &str) -> String {
    digest_of(secret.as_bytes())
}

/// The same digest of something that is bytes and not text, such as a passkey's id.
pub fn digest_of(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_secrets_differ_and_carry_their_prefix() {
        let (first, second) = (generate("rfs"), generate("rfs"));
        assert_ne!(first, second);
        assert!(first.starts_with("rfs_"));
        assert_eq!(digest(&first).len(), 64);
    }
}
