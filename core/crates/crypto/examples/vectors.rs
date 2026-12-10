//! Write the contract's vectors: sealed forms made here, with what each must open to.
//!
//!   cargo run -p riffle-core-crypto --example vectors > core/contracts/crypto/vectors.jsonl
//!
//! Every key and nonce is random, so a second run writes different vectors that say the
//! same thing. The vectors that are kept are the record of what this version wrote: a later
//! version must still open them.

use riffle_core_api::{Opened, SpaceKey, to_json};
use riffle_core_crypto as crypto;
use serde_json::{Value, json};

const USER: &str = "5b0e3c1e-6f0a-4d53-9a55-2f1f3c1f7a01";
const SPACE: &str = "0c7d2a44-93b8-4c0e-8f3e-6a1d9b6e2f02";
const ROW: &str = "a3f1c2d4-5e6f-4a7b-8c9d-0e1f2a3b4c03";
const REQUEST: &str = "e9d8c7b6-a5f4-4e3d-9c2b-1a0f9e8d7c04";
const CREDENTIAL: &str = "credential-one";

/// One vector: a function, its arguments by name, and the result without its stamp.
fn vector(name: &str, function: &str, arguments: Value, result: &Opened) {
    let mut expected: Value = serde_json::from_str(&to_json(result)).unwrap();
    expected.as_object_mut().unwrap().remove("stamp");
    let line = json!({
        "name": name, "function": function, "arguments": arguments, "expected": expected,
    });
    println!("{line}");
}

/// The same arguments with one of them replaced.
fn with(arguments: &Value, key: &str, value: Value) -> Value {
    let mut arguments = arguments.clone();
    arguments[key] = value;
    arguments
}

fn text(arguments: &Value, key: &str) -> String {
    arguments[key].as_str().unwrap().to_owned()
}

fn unlock_by_recovery(name: &str, arguments: Value) {
    let (user, key_id) = (text(&arguments, "user_id"), text(&arguments, "key_id"));
    let (wrapped, words) = (text(&arguments, "wrapped"), text(&arguments, "words"));
    let result = crypto::unlock_by_recovery(&user, &key_id, &wrapped, &words);
    vector(name, "unlock_by_recovery", arguments, &result);
}

fn unlock_by_prf(name: &str, arguments: Value) {
    let result = crypto::unlock_by_prf(
        &text(&arguments, "user_id"),
        &text(&arguments, "key_id"),
        &text(&arguments, "wrapped"),
        &text(&arguments, "prf_output"),
        &text(&arguments, "credential_id"),
    );
    vector(name, "unlock_by_prf", arguments, &result);
}

fn unlock_by_passphrase(name: &str, arguments: Value) {
    let params = serde_json::from_value(arguments["kdf_params"].clone()).unwrap();
    let result = crypto::unlock_by_passphrase(
        &text(&arguments, "user_id"),
        &text(&arguments, "key_id"),
        &text(&arguments, "wrapped"),
        &params,
        &text(&arguments, "passphrase"),
    );
    vector(name, "unlock_by_passphrase", arguments, &result);
}

fn unlock_by_approval(name: &str, arguments: Value) {
    let result = crypto::unlock_by_approval(
        &text(&arguments, "user_id"),
        &text(&arguments, "request_id"),
        &text(&arguments, "approval"),
        &text(&arguments, "device_secret_key"),
    );
    vector(name, "unlock_by_approval", arguments, &result);
}

fn decrypt_row(name: &str, arguments: Value) {
    let keys: Vec<SpaceKey> = serde_json::from_value(arguments["keys"].clone()).unwrap();
    let version = u32::try_from(arguments["version"].as_u64().unwrap()).unwrap();
    let result = crypto::decrypt_row(
        &keys,
        &text(&arguments, "key_id"),
        &text(&arguments, "space_id"),
        &text(&arguments, "row_id"),
        version,
        &text(&arguments, "ciphertext"),
    );
    vector(name, "decrypt_row", arguments, &result);
}

/// A sealed form with its first byte, the version of the form, replaced.
fn at_version(sealed: &str, version: u8) -> String {
    let mut bytes = crypto::decode(sealed, "sealed").unwrap().to_vec();
    bytes[0] = version;
    crypto::encode(&bytes)
}

fn main() {
    let account = crypto::new_account(USER);
    let master = account.master_key.unwrap();
    let words = account.recovery_words.unwrap();
    let keys = account.keys.unwrap();
    let key_id = keys.key_id.as_str();

    let by_recovery = json!({
        "user_id": USER, "key_id": key_id, "wrapped": keys.wrapped_by_recovery, "words": words,
    });
    unlock_by_recovery(
        "the recovery words open the master key",
        by_recovery.clone(),
    );
    let loud = json!(format!("  {}  ", words.to_uppercase().replace(' ', "\n")));
    unlock_by_recovery(
        "the recovery words are read whatever their case and spacing",
        with(&by_recovery, "words", loud),
    );
    let mut reordered: Vec<&str> = words.split(' ').collect();
    reordered.swap(0, 1);
    unlock_by_recovery(
        "recovery words out of order are not the recovery words",
        with(&by_recovery, "words", json!(reordered.join(" "))),
    );
    unlock_by_recovery(
        "a master key wrapped for one account does not open for another",
        with(&by_recovery, "user_id", json!(SPACE)),
    );

    let shown = crypto::recovery_words(USER, key_id, &master, &keys.recovery_wrapped_by_master);
    let arguments = json!({
        "user_id": USER, "key_id": key_id, "master_key": master,
        "recovery_wrapped_by_master": keys.recovery_wrapped_by_master,
    });
    vector(
        "the master key shows the recovery words again",
        "recovery_words",
        arguments,
        &shown,
    );

    let prf_output = crypto::encode(&(0..32).collect::<Vec<u8>>());
    let wrapped = crypto::wrap_by_prf(USER, key_id, &master, &prf_output, CREDENTIAL);
    let by_prf = json!({
        "user_id": USER, "key_id": key_id, "wrapped": wrapped.sealed.unwrap(),
        "prf_output": prf_output, "credential_id": CREDENTIAL,
    });
    unlock_by_prf("a passkey's output opens the master key", by_prf.clone());
    unlock_by_prf(
        "a master key wrapped for one passkey does not open for another",
        with(&by_prf, "credential_id", json!("credential-two")),
    );

    // The passphrase is wrapped with its letter composed and unlocked with it decomposed.
    let wrapped = crypto::wrap_by_passphrase(USER, key_id, &master, "caf\u{e9} au lait, 4 sugars");
    let by_passphrase = json!({
        "user_id": USER, "key_id": key_id, "wrapped": wrapped.sealed.unwrap(),
        "kdf_params": wrapped.kdf_params.unwrap(), "passphrase": "caf\u{e9} au lait, 4 sugars",
    });
    unlock_by_passphrase("a passphrase opens the master key", by_passphrase.clone());
    unlock_by_passphrase(
        "a passphrase is the same however its letters were composed",
        with(
            &by_passphrase,
            "passphrase",
            json!("cafe\u{301} au lait, 4 sugars"),
        ),
    );
    unlock_by_passphrase(
        "another passphrase does not open the master key",
        with(
            &by_passphrase,
            "passphrase",
            json!("cafe au lait, 4 sugars"),
        ),
    );

    let device = crypto::new_device_keys();
    let approval = crypto::approve_device(USER, REQUEST, &master, &device.public_key.unwrap());
    let by_approval = json!({
        "user_id": USER, "request_id": REQUEST, "approval": approval.sealed.unwrap(),
        "device_secret_key": device.secret_key.unwrap(),
    });
    unlock_by_approval(
        "a new device opens the master key a signed-in device sent it",
        by_approval.clone(),
    );
    unlock_by_approval(
        "an approval does not open for another request",
        with(&by_approval, "request_id", json!(ROW)),
    );
    let other = crypto::new_device_keys().secret_key.unwrap();
    unlock_by_approval(
        "an approval does not open on another device",
        with(&by_approval, "device_secret_key", json!(other)),
    );

    let first = crypto::new_space_key(SPACE, &master);
    let (first_key, first_wrapped) = (first.key.unwrap(), first.wrapped_by_master.unwrap());
    let arguments = json!({
        "space_id": SPACE, "key_id": first_key.key_id, "master_key": master,
        "wrapped": first_wrapped,
    });
    let unwrapped = crypto::unwrap_space_key(SPACE, &first_key.key_id, &master, &first_wrapped);
    vector(
        "the master key opens a space's key",
        "unwrap_space_key",
        arguments.clone(),
        &unwrapped,
    );
    let elsewhere = crypto::unwrap_space_key(USER, &first_key.key_id, &master, &first_wrapped);
    vector(
        "a space's key does not open for another space",
        "unwrap_space_key",
        with(&arguments, "space_id", json!(USER)),
        &elsewhere,
    );

    // The space's key is rotated: the row written first is still read by its key's id.
    let second_key = crypto::new_space_key(SPACE, &master).key.unwrap();
    let contents = r#"{"name":"Trades — naïve 日本語","count":4}"#;
    let old = crypto::encrypt_row(&first_key, SPACE, ROW, 1, contents);
    let new = crypto::encrypt_row(&second_key, SPACE, ROW, 2, r#"{"name":"Trades"}"#);
    let row = json!({
        "keys": [first_key, second_key], "key_id": first_key.key_id, "space_id": SPACE,
        "row_id": ROW, "version": 1, "ciphertext": old.sealed.clone().unwrap(),
    });
    decrypt_row("a row is read at its place", row.clone());
    let rewritten = with(&row, "key_id", json!(second_key.key_id));
    let rewritten = with(&rewritten, "version", json!(2));
    decrypt_row(
        "a row written after the key was rotated is read by the new key",
        with(&rewritten, "ciphertext", json!(new.sealed.unwrap())),
    );
    decrypt_row(
        "a row does not open as another version of itself",
        with(&row, "version", json!(2)),
    );
    decrypt_row(
        "a row does not open as another row",
        with(&row, "row_id", json!(REQUEST)),
    );
    decrypt_row(
        "a row does not open in another space",
        with(&row, "space_id", json!(USER)),
    );
    decrypt_row(
        "a row does not open under another of the space's keys",
        with(&row, "key_id", json!(second_key.key_id)),
    );
    decrypt_row(
        "a row under a key the device does not hold names the key",
        with(&row, "key_id", json!(REQUEST)),
    );
    let sealed = old.sealed.unwrap();
    decrypt_row(
        "a row sealed in a newer form asks for an update",
        with(&row, "ciphertext", json!(at_version(&sealed, 2))),
    );
    decrypt_row(
        "a row cut short is malformed",
        with(&row, "ciphertext", json!(sealed[..20])),
    );
    decrypt_row(
        "a ciphertext that is not base64url is malformed",
        with(&row, "ciphertext", json!("not/base64+text==")),
    );
}
