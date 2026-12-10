//! What crosses for the cryptography of private data.
//!
//! Keys, wrapped keys, and ciphertexts cross as text, in base64url without padding. A field
//! or result named `opened` holds a secret in the clear: a host keeps it in the platform's
//! key store or in memory, and never writes it to a file or sends it anywhere.

use crate::{Problem, Stamp};

record! {
    /// How a passphrase was stretched into a key, kept beside what the key wraps.
    pub struct KdfParams {
        /// The algorithm, which is `argon2id`.
        pub algorithm: String,
        /// The memory it used, in kibibytes.
        pub memory_kib: u32,
        /// How many iterations it ran.
        pub iterations: u32,
        /// How many lanes it ran in.
        pub parallelism: u32,
        /// The random 16-byte salt, as base64url text.
        pub salt: String,
    }
}

record! {
    /// The parts of a new account's keys that the service stores.
    pub struct AccountKeys {
        /// The id of the account's master and recovery keys, a random UUID.
        pub key_id: String,
        /// The master key wrapped by the recovery key, as base64url text.
        pub wrapped_by_recovery: String,
        /// The recovery key wrapped by the master key, as base64url text.
        pub recovery_wrapped_by_master: String,
        /// The person's X25519 public key, as base64url text.
        pub public_key: String,
    }
}

record! {
    /// A new account's keys: the master key and the recovery words for the device, and the
    /// wrapped forms for the service.
    pub struct NewAccount {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The master key in the clear, as base64url text; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub master_key: Option<String>,
        /// The recovery key as 24 words; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub recovery_words: Option<String>,
        /// The parts the service stores; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub keys: Option<AccountKeys>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Something protected, which may be stored and sent: a wrapped key or a ciphertext.
    pub struct Sealed {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The wrapped key or ciphertext, as base64url text; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub sealed: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A secret in the clear: a key, a row's contents, or the recovery words.
    pub struct Opened {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The secret in the clear, as text; absent when it could not be opened.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub opened: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A master key wrapped by a passphrase, with how the passphrase was stretched.
    pub struct PassphraseWrap {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The wrapped master key, as base64url text; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub sealed: Option<String>,
        /// How the passphrase was stretched; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub kdf_params: Option<KdfParams>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A key that encrypts a space's rows, with the id that travels with every ciphertext.
    pub struct SpaceKey {
        /// The key's id, a random UUID.
        pub key_id: String,
        /// The key in the clear, as base64url text.
        pub key: String,
    }
}

record! {
    /// A new space key for the device, and its wrapped form for the service.
    pub struct NewSpaceKey {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The new key, for the device; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key: Option<SpaceKey>,
        /// The key wrapped by the master key, as base64url text; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub wrapped_by_master: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A device's own key pair, made so that a signed-in device can send it the master key.
    pub struct DeviceKeys {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The device's X25519 public key, as base64url text; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub public_key: Option<String>,
        /// The device's X25519 secret key, as base64url text; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub secret_key: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
