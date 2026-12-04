//! What crosses for the cryptography of private data.
//!
//! Keys, wrapped keys, and ciphertexts cross as text, in base64url without padding. A field
//! or result named `opened` holds a secret in the clear: a host keeps it in the platform's
//! key store or in memory, and never writes it to a file or sends it anywhere.

use crate::{Problem, Stamp};

record! {
    /// How a passphrase was stretched into a key, kept beside what the key wraps.
    pub struct KdfParams {
        pub algorithm: String,
        pub memory_kib: u32,
        pub iterations: u32,
        pub parallelism: u32,
        pub salt: String,
    }
}

record! {
    /// The parts of a new account's keys that the service stores.
    pub struct AccountKeys {
        pub key_id: String,
        pub wrapped_by_recovery: String,
        pub recovery_wrapped_by_master: String,
        pub public_key: String,
    }
}

record! {
    /// A new account's keys: the master key and the recovery words for the device, and the
    /// wrapped forms for the service.
    pub struct NewAccount {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub master_key: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub recovery_words: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub keys: Option<AccountKeys>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Something protected, which may be stored and sent: a wrapped key or a ciphertext.
    pub struct Sealed {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub sealed: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A secret in the clear: a key, a row's contents, or the recovery words.
    pub struct Opened {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub opened: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A master key wrapped by a passphrase, with how the passphrase was stretched.
    pub struct PassphraseWrap {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub sealed: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub kdf_params: Option<KdfParams>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A key that encrypts a space's rows, with the id that travels with every ciphertext.
    pub struct SpaceKey {
        pub key_id: String,
        pub key: String,
    }
}

record! {
    /// A new space key for the device, and its wrapped form for the service.
    pub struct NewSpaceKey {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key: Option<SpaceKey>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub wrapped_by_master: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A device's own key pair, made so that a signed-in device can send it the master key.
    pub struct DeviceKeys {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub public_key: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub secret_key: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
