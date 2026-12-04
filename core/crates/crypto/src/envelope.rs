//! The one sealed form: a version byte, a nonce, and XChaCha20-Poly1305's ciphertext.
//!
//! What a ciphertext belongs to is its associated data, so a ciphertext moved to another
//! place does not open there.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use riffle_core_api::{Code, Problem};
use zeroize::Zeroizing;

use crate::text::{problem, random};

/// The version of the sealed form this core writes.
const VERSION: u8 = 1;
const NONCE_BYTES: usize = 24;

pub(crate) type Key = Zeroizing<[u8; 32]>;

/// Join a label and its parts so that no two different lists of parts give the same bytes:
/// the label, then each part behind its length as four little-endian bytes.
pub(crate) fn associated(label: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut data = label.as_bytes().to_vec();
    for part in parts {
        let length = u32::try_from(part.len()).expect("an identifier is short");
        data.extend_from_slice(&length.to_le_bytes());
        data.extend_from_slice(part);
    }
    data
}

fn cipher(key: &Key) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new_from_slice(key.as_slice()).expect("a key is the cipher's key length")
}

/// Seal a plaintext under a key with a fresh random nonce.
pub(crate) fn seal(key: &Key, associated: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, Problem> {
    let mut nonce = [0; NONCE_BYTES];
    random(&mut nonce)?;
    Ok(seal_with(key, &nonce, associated, plaintext))
}

/// Seal with a given nonce. A nonce must never be used twice with one key, so everything
/// but the known-answer tests calls `seal`.
pub(crate) fn seal_with(
    key: &Key,
    nonce: &[u8; NONCE_BYTES],
    associated: &[u8],
    plaintext: &[u8],
) -> Vec<u8> {
    let payload = Payload {
        msg: plaintext,
        aad: associated,
    };
    let ciphertext = cipher(key)
        .encrypt(&XNonce::from(*nonce), payload)
        .expect("a row is far shorter than the cipher's limit");
    let mut sealed = Vec::with_capacity(1 + NONCE_BYTES + ciphertext.len());
    sealed.push(VERSION);
    sealed.extend_from_slice(nonce);
    sealed.extend_from_slice(&ciphertext);
    sealed
}

/// Open a sealed form. `what` names it in the problem when it does not open.
pub(crate) fn open(
    key: &Key,
    associated: &[u8],
    sealed: &[u8],
    what: &str,
) -> Result<Zeroizing<Vec<u8>>, Problem> {
    let Some((version, rest)) = sealed.split_first() else {
        return Err(problem(Code::CryptoMalformed, what));
    };
    if *version > VERSION {
        let params = [
            ("what", "sealed".into()),
            ("name", u32::from(*version).into()),
        ];
        return Err(Problem::new(Code::UpdateRequired, "", &params));
    }
    if *version != VERSION || rest.len() < NONCE_BYTES {
        return Err(problem(Code::CryptoMalformed, what));
    }
    let (nonce, ciphertext) = rest.split_at(NONCE_BYTES);
    let nonce = XNonce::try_from(nonce).expect("the nonce was split at its length");
    let payload = Payload {
        msg: ciphertext,
        aad: associated,
    };
    cipher(key)
        .decrypt(&nonce, payload)
        .map(Zeroizing::new)
        .map_err(|_| problem(Code::CryptoCannotOpen, what))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        let digit = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
        (0..text.len()).step_by(2).map(digit).collect()
    }

    /// The example of the XChaCha20-Poly1305 draft (draft-irtf-cfrg-xchacha, appendix A.3.1).
    #[test]
    fn sealing_gives_the_published_example_of_the_cipher() {
        let key: [u8; 32] = std::array::from_fn(|at| 0x80 + at as u8);
        let nonce: [u8; 24] = std::array::from_fn(|at| 0x40 + at as u8);
        let associated = hex("50515253c0c1c2c3c4c5c6c7");
        let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only \
                          one tip for the future, sunscreen would be it.";
        let sealed = seal_with(&Zeroizing::new(key), &nonce, &associated, plaintext);
        let (ciphertext, tag) = sealed[1 + NONCE_BYTES..].split_at(plaintext.len());
        assert_eq!(sealed[0], VERSION);
        assert_eq!(&sealed[1..=NONCE_BYTES], nonce);
        assert_eq!(&ciphertext[..16], hex("bd6d179d3e83d43b9576579493c0e939"));
        assert_eq!(tag, hex("c0875924c1c7987947deafd8780acf49"));
    }

    #[test]
    fn a_sealed_form_opens_only_with_its_key_and_what_it_belongs_to() {
        let key = Zeroizing::new([7; 32]);
        let sealed = seal(&key, b"here", b"a secret").unwrap();
        assert_eq!(*open(&key, b"here", &sealed, "row").unwrap(), b"a secret");
        let moved = open(&key, b"there", &sealed, "row").unwrap_err();
        assert_eq!(moved.code, "crypto.cannot_open");
        let other = open(&Zeroizing::new([8; 32]), b"here", &sealed, "row").unwrap_err();
        assert_eq!(other.code, "crypto.cannot_open");
    }

    #[test]
    fn two_seals_of_one_plaintext_differ() {
        let key = Zeroizing::new([7; 32]);
        assert_ne!(
            seal(&key, b"", b"same").unwrap(),
            seal(&key, b"", b"same").unwrap()
        );
    }

    #[test]
    fn a_newer_sealed_form_asks_for_an_update_and_a_broken_one_is_malformed() {
        let key = Zeroizing::new([7; 32]);
        let mut sealed = seal(&key, b"", b"x").unwrap();
        sealed[0] = VERSION + 1;
        assert_eq!(
            open(&key, b"", &sealed, "row").unwrap_err().code,
            "update_required"
        );
        assert_eq!(
            open(&key, b"", &[], "row").unwrap_err().code,
            "crypto.malformed"
        );
        assert_eq!(
            open(&key, b"", &[1, 2, 3], "row").unwrap_err().code,
            "crypto.malformed"
        );
    }
}
