//! A person's keys from the first device to the last: made once, unlocked by each method,
//! used to read a row on another device, rotated, and destroyed.

use riffle_core_api::{NewAccount, SpaceKey};
use riffle_core_crypto as crypto;

const USER: &str = "user-1";
const SPACE: &str = "space-1";

struct Account {
    master_key: String,
    recovery_words: String,
    key_id: String,
    wrapped_by_recovery: String,
    recovery_wrapped_by_master: String,
}

fn account() -> Account {
    let NewAccount {
        master_key,
        recovery_words,
        keys,
        problems,
        ..
    } = crypto::new_account(USER);
    assert_eq!(problems, []);
    let keys = keys.unwrap();
    Account {
        master_key: master_key.unwrap(),
        recovery_words: recovery_words.unwrap(),
        key_id: keys.key_id,
        wrapped_by_recovery: keys.wrapped_by_recovery,
        recovery_wrapped_by_master: keys.recovery_wrapped_by_master,
    }
}

fn space_key(master_key: &str) -> (SpaceKey, String) {
    let made = crypto::new_space_key(SPACE, master_key);
    assert_eq!(made.problems, []);
    (made.key.unwrap(), made.wrapped_by_master.unwrap())
}

fn code(problems: &[riffle_core_api::Problem]) -> &str {
    assert_eq!(problems.len(), 1, "{problems:?}");
    &problems[0].code
}

#[test]
fn the_recovery_words_unlock_the_master_key_on_another_device() {
    let account = account();
    let unlocked = crypto::unlock_by_recovery(
        USER,
        &account.key_id,
        &account.wrapped_by_recovery,
        &account.recovery_words,
    );
    assert_eq!(unlocked.opened, Some(account.master_key.clone()));

    let other = self::account();
    let wrong = crypto::unlock_by_recovery(
        USER,
        &account.key_id,
        &account.wrapped_by_recovery,
        &other.recovery_words,
    );
    assert_eq!(code(&wrong.problems), "crypto.cannot_open");
    assert_eq!(wrong.opened, None);
}

#[test]
fn a_signed_in_device_can_show_the_recovery_words_again() {
    let account = account();
    let shown = crypto::recovery_words(
        USER,
        &account.key_id,
        &account.master_key,
        &account.recovery_wrapped_by_master,
    );
    assert_eq!(shown.opened, Some(account.recovery_words));
}

#[test]
fn a_passkey_that_can_derive_a_key_unlocks_the_master_key() {
    let account = account();
    let output = crypto::encode(&[0x5a; 32]);
    let wrapped = crypto::wrap_by_prf(
        USER,
        &account.key_id,
        &account.master_key,
        &output,
        "credential-1",
    );
    let wrapped = wrapped.sealed.unwrap();
    let unlock = |output: &str, credential: &str| {
        crypto::unlock_by_prf(USER, &account.key_id, &wrapped, output, credential)
    };
    assert_eq!(
        unlock(&output, "credential-1").opened,
        Some(account.master_key.clone())
    );
    assert_eq!(
        code(&unlock(&crypto::encode(&[0x5b; 32]), "credential-1").problems),
        "crypto.cannot_open"
    );
    assert_eq!(
        code(&unlock(&output, "credential-2").problems),
        "crypto.cannot_open"
    );
}

#[test]
fn a_passphrase_unlocks_the_master_key_with_the_stretch_stored_beside_it() {
    let account = account();
    let wrapped = crypto::wrap_by_passphrase(
        USER,
        &account.key_id,
        &account.master_key,
        "correct horse battery",
    );
    assert_eq!(wrapped.problems, []);
    let params = wrapped.kdf_params.unwrap();
    assert_eq!(
        (
            params.algorithm.as_str(),
            params.memory_kib,
            params.iterations,
            params.parallelism
        ),
        ("argon2id", 65_536, 3, 4)
    );
    let sealed = wrapped.sealed.unwrap();
    let unlocked = crypto::unlock_by_passphrase(
        USER,
        &account.key_id,
        &sealed,
        &params,
        "correct horse battery",
    );
    assert_eq!(unlocked.opened, Some(account.master_key.clone()));
    let wrong = crypto::unlock_by_passphrase(
        USER,
        &account.key_id,
        &sealed,
        &params,
        "correct house battery",
    );
    assert_eq!(code(&wrong.problems), "crypto.cannot_open");
}

#[test]
fn a_signed_in_device_sends_the_master_key_to_a_new_device_and_to_no_other() {
    let account = account();
    let new_device = crypto::new_device_keys();
    let (public, secret) = (
        new_device.public_key.unwrap(),
        new_device.secret_key.unwrap(),
    );
    let approval = crypto::approve_device(USER, "request-1", &account.master_key, &public);
    let approval = approval.sealed.unwrap();

    let unlocked = crypto::unlock_by_approval(USER, "request-1", &approval, &secret);
    assert_eq!(unlocked.opened, Some(account.master_key.clone()));

    let another = crypto::new_device_keys().secret_key.unwrap();
    let stolen = crypto::unlock_by_approval(USER, "request-1", &approval, &another);
    assert_eq!(code(&stolen.problems), "crypto.cannot_open");
    let replayed = crypto::unlock_by_approval(USER, "request-2", &approval, &secret);
    assert_eq!(code(&replayed.problems), "crypto.cannot_open");
}

#[test]
fn a_row_encrypted_on_one_device_is_read_on_another_and_nowhere_else() {
    let account = account();
    let (key, wrapped) = space_key(&account.master_key);
    let row = r#"{"condition":"near_mint","note":"from the shop"}"#;
    let sealed = crypto::encrypt_row(&key, SPACE, "row-1", 3, row)
        .sealed
        .unwrap();

    // The other device holds only the master key and what the service stores.
    let unwrapped = crypto::unwrap_space_key(SPACE, &key.key_id, &account.master_key, &wrapped);
    let keys = [SpaceKey {
        key_id: key.key_id.clone(),
        key: unwrapped.opened.unwrap(),
    }];
    let read = |space: &str, row: &str, version| {
        crypto::decrypt_row(&keys, &key.key_id, space, row, version, &sealed)
    };
    assert_eq!(read(SPACE, "row-1", 3).opened.as_deref(), Some(row));
    assert_eq!(
        code(&read(SPACE, "row-2", 3).problems),
        "crypto.cannot_open"
    );
    assert_eq!(
        code(&read(SPACE, "row-1", 4).problems),
        "crypto.cannot_open"
    );
    assert_eq!(
        code(&read("space-2", "row-1", 3).problems),
        "crypto.cannot_open"
    );
}

#[test]
fn a_rotated_space_key_encrypts_new_writes_and_old_rows_are_read_by_their_key_id() {
    let account = account();
    let (old, _) = space_key(&account.master_key);
    let (new, _) = space_key(&account.master_key);
    assert_ne!(old.key_id, new.key_id);
    let before = crypto::encrypt_row(&old, SPACE, "row-1", 1, "before")
        .sealed
        .unwrap();
    let after = crypto::encrypt_row(&new, SPACE, "row-1", 2, "after")
        .sealed
        .unwrap();

    let both = [old.clone(), new.clone()];
    let read = |keys: &[SpaceKey], key_id: &str, version, sealed: &str| {
        crypto::decrypt_row(keys, key_id, SPACE, "row-1", version, sealed)
    };
    assert_eq!(
        read(&both, &old.key_id, 1, &before).opened.as_deref(),
        Some("before")
    );
    assert_eq!(
        read(&both, &new.key_id, 2, &after).opened.as_deref(),
        Some("after")
    );

    // Once every row is written again under the new key, the old key is not needed.
    let only_new = [new.clone()];
    assert_eq!(
        read(&only_new, &new.key_id, 2, &after).opened.as_deref(),
        Some("after")
    );
    assert_eq!(
        code(&read(&only_new, &old.key_id, 1, &before).problems),
        "crypto.key_unknown"
    );
}

#[test]
fn a_restored_backup_of_the_rows_cannot_be_read_once_the_wrapped_keys_are_destroyed() {
    let account = account();
    let (key, wrapped_space_key) = space_key(&account.master_key);
    let sealed = crypto::encrypt_row(&key, SPACE, "row-1", 1, "private")
        .sealed
        .unwrap();
    let prf_output = crypto::encode(&[0x5a; 32]);

    // Deleting the account destroyed the wrapped master keys. The backup still holds the
    // wrapped space key and the row, and the person still has every secret they ever had.
    // None of those secrets is the master key, so the space key stays wrapped.
    let recovery_secret =
        crypto::unlock_by_recovery(USER, &account.key_id, "", &account.recovery_words);
    assert_eq!(recovery_secret.opened, None);
    for not_the_master in [
        prf_output.as_str(),
        key.key_id.as_str(),
        wrapped_space_key.as_str(),
    ] {
        let unwrapped =
            crypto::unwrap_space_key(SPACE, &key.key_id, not_the_master, &wrapped_space_key);
        assert_eq!(unwrapped.opened, None);
    }
    let guess = SpaceKey {
        key_id: key.key_id.clone(),
        key: prf_output,
    };
    let read = crypto::decrypt_row(&[guess], &key.key_id, SPACE, "row-1", 1, &sealed);
    assert_eq!(code(&read.problems), "crypto.cannot_open");
}

#[test]
fn a_file_is_encrypted_for_its_place_like_a_row() {
    let account = account();
    let (key, _) = space_key(&account.master_key);
    let sealed = crypto::encrypt_asset(&key, SPACE, "asset-1", b"\x89PNG").unwrap();
    let keys = [key.clone()];
    let read = |asset: &str| crypto::decrypt_asset(&keys, &key.key_id, SPACE, asset, &sealed);
    assert_eq!(read("asset-1").unwrap(), b"\x89PNG");
    assert_eq!(read("asset-2").unwrap_err().code, "crypto.cannot_open");
}

#[test]
fn text_that_is_not_a_key_is_named_as_malformed() {
    let sealed = crypto::wrap_by_prf(USER, "key-1", "not a key", "also not", "credential-1");
    assert_eq!(code(&sealed.problems), "crypto.malformed");
    let short = crypto::encode(&[1; 16]);
    let made = crypto::new_space_key(SPACE, &short);
    assert_eq!(code(&made.problems), "crypto.malformed");
}
