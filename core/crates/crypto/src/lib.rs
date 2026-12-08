//! The cryptography of private data, one implementation for every client.
//!
//! A person has a master key, made on their first device. It leaves a device only wrapped:
//! by a key from a passkey, by the recovery key, or by a passphrase. A space has a key,
//! wrapped by the master key, that encrypts its rows; each ciphertext is bound to its row's
//! space, id, and version. The service holds wrapped keys and ciphertext and can read
//! neither, and destroying the wrapped keys makes every copy of the ciphertext unreadable.
//!
//! Nothing here is a cipher written for Riffle. Rows and wrapped keys are sealed with
//! XChaCha20-Poly1305, a passphrase is stretched with Argon2id, keys are derived with
//! HKDF-SHA256, and a new device is sent the master key by RFC 9180's hybrid encryption over
//! X25519. The forms are written out in `core/contracts/crypto/`.
//!
//! The crate owns no storage and no network. It asks its host for one thing, randomness,
//! from the operating system or, in a browser, from the browser.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod envelope;
mod keys;
mod rows;
mod text;

use riffle_core_api::{Opened, Problem, Sealed, Stamp};

pub use keys::{
    PRF_INPUT, approve_device, new_account, new_device_keys, new_space_key, recovery_words,
    unlock_by_approval, unlock_by_passphrase, unlock_by_prf, unlock_by_recovery, unwrap_space_key,
    wrap_by_passphrase, wrap_by_prf,
};
pub use rows::{decrypt_asset, decrypt_row, encrypt_asset, encrypt_row};
pub use text::{decode, encode, new_id};

/// A protected result: the sealed bytes as text, or the problem.
fn sealed(result: Result<Vec<u8>, Problem>) -> Sealed {
    let (sealed, problems) = match result {
        Ok(bytes) => (Some(encode(&bytes)), Vec::new()),
        Err(problem) => (None, vec![problem]),
    };
    Sealed {
        stamp: Stamp::new(None),
        sealed,
        problems,
    }
}

/// A result in the clear: the secret as text, or the problem.
fn opened(result: Result<String, Problem>) -> Opened {
    let (opened, problems) = match result {
        Ok(text) => (Some(text), Vec::new()),
        Err(problem) => (None, vec![problem]),
    };
    Opened {
        stamp: Stamp::new(None),
        opened,
        problems,
    }
}
