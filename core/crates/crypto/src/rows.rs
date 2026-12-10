//! The encryption of a row, and of a file a person keeps with their rows.

use riffle_core_api::{Code, Opened, Problem, Sealed, SpaceKey};

use crate::envelope::{associated, open, seal};
use crate::text::{decode, key};
use crate::{opened, sealed};

/// What a row's ciphertext belongs to: its space, its id, and its version, so that it opens
/// nowhere else.
fn row(space_id: &str, row_id: &str, version: u32) -> Vec<u8> {
    let version = u64::from(version).to_le_bytes();
    associated(
        "riffle.row.v1",
        &[space_id.as_bytes(), row_id.as_bytes(), &version],
    )
}

fn asset(space_id: &str, asset_id: &str) -> Vec<u8> {
    associated(
        "riffle.asset.v1",
        &[space_id.as_bytes(), asset_id.as_bytes()],
    )
}

/// The key with an id, from the keys a device holds.
fn find<'a>(keys: &'a [SpaceKey], key_id: &str) -> Result<&'a SpaceKey, Problem> {
    let unknown = || Problem::new(Code::CryptoKeyUnknown, "", &[("key_id", key_id.into())]);
    keys.iter()
        .find(|key| key.key_id == key_id)
        .ok_or_else(unknown)
}

/// Encrypt a row's contents for its place: a space, a row, and the version it will have.
pub fn encrypt_row(
    key: &SpaceKey,
    space_id: &str,
    row_id: &str,
    version: u32,
    plaintext: &str,
) -> Sealed {
    sealed(
        key_of(key)
            .and_then(|key| seal(&key, &row(space_id, row_id, version), plaintext.as_bytes())),
    )
}

/// Decrypt a row's contents with the key its ciphertext names.
pub fn decrypt_row(
    keys: &[SpaceKey],
    key_id: &str,
    space_id: &str,
    row_id: &str,
    version: u32,
    ciphertext: &str,
) -> Opened {
    opened((|| {
        let key = key_of(find(keys, key_id)?)?;
        let ciphertext = decode(ciphertext, "ciphertext")?;
        let plaintext = open(&key, &row(space_id, row_id, version), &ciphertext, "row")?;
        String::from_utf8(plaintext.to_vec())
            .map_err(|_| Problem::new(Code::CryptoMalformed, "", &[("what", "row".into())]))
    })())
}

/// Encrypt a file a person keeps with their rows, such as a photograph or a game log.
pub fn encrypt_asset(
    key: &SpaceKey,
    space_id: &str,
    asset_id: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, Problem> {
    seal(&key_of(key)?, &asset(space_id, asset_id), bytes)
}

/// Decrypt a file with the key its record names.
pub fn decrypt_asset(
    keys: &[SpaceKey],
    key_id: &str,
    space_id: &str,
    asset_id: &str,
    sealed: &[u8],
) -> Result<Vec<u8>, Problem> {
    let key = key_of(find(keys, key_id)?)?;
    open(&key, &asset(space_id, asset_id), sealed, "asset").map(|bytes| bytes.to_vec())
}

fn key_of(space_key: &SpaceKey) -> Result<crate::envelope::Key, Problem> {
    key(&space_key.key, "space_key")
}
