//! A person's keys: the master key, the three ways it is wrapped, approval of a new device,
//! and the keys of a space.

use argon2::{Algorithm, Argon2, Params, Version};
use bip39::{Language, Mnemonic};
use hkdf::Hkdf;
use hpke::aead::ChaCha20Poly1305;
use hpke::kdf::HkdfSha256;
use hpke::kem::X25519HkdfSha256;
use hpke::{Deserializable, Kem, OpModeR, OpModeS, Serializable};
use riffle_core_api::{
    AccountKeys, Code, DeviceKeys, KdfParams, NewAccount, NewSpaceKey, Opened, PassphraseWrap,
    Problem, Sealed, SpaceKey, Stamp, saturate,
};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::envelope::{Key, associated, open, seal};
use crate::text::{decode, encode, key, new_id, problem, random, random_key};
use crate::{opened, sealed};

/// What every client asks a passkey's pseudo-random function for, and the purpose of the key
/// derived from what it gives, which wraps the master key. Every client must ask for the same
/// input, or a passkey made on one will not unlock on another; a new input is a new version.
pub const PRF_INPUT: &str = "riffle.kek.prf.v1";
const WRAP: &str = "riffle.wrap.v1";
const APPROVAL: &str = "riffle.approval.v1";
/// The version of the approval form: the sender's one-time public key, then the ciphertext.
const APPROVAL_VERSION: u8 = 1;

/// The stretch a new passphrase gets: the second recommended setting of RFC 9106, which
/// suits a device short of memory. It is stored beside what it wraps, so it can be raised.
const MEMORY_KIB: u32 = 64 * 1024;
const ITERATIONS: u32 = 3;
const PARALLELISM: u32 = 4;
const SALT_BYTES: usize = 16;
/// The fewest and most characters a new passphrase may have. Fifteen is the least NIST
/// SP 800-63B-4 allows for a password used alone, as this one is when it unlocks the master
/// key; 256 is well past the 64 it asks to be allowed.
const PASSPHRASE_LEAST: u32 = 15;
const PASSPHRASE_MOST: u32 = 256;
/// The most a stored stretch may ask of a device, so that a wrong record cannot exhaust it.
const MOST_MEMORY_KIB: u32 = 1024 * 1024;
const MOST_ITERATIONS: u32 = 64;
const MOST_PARALLELISM: u32 = 16;

/// Derive a key for one purpose from keying material that is already uniformly random.
fn derive(material: &[u8], purpose: &str) -> Key {
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(None, material)
        .expand(purpose.as_bytes(), key.as_mut())
        .expect("a key is a valid length for the derivation");
    key
}

/// The key under the master key that wraps other keys.
fn wrapping_key(master: &Key) -> Key {
    derive(master.as_ref(), "riffle.master.wrap.v1")
}

/// What a wrapped key belongs to: its purpose, its owner, and its id.
fn belongs(purpose: &str, owner: &str, key_id: &str, also: &[u8]) -> Vec<u8> {
    let parts = [
        purpose.as_bytes(),
        owner.as_bytes(),
        key_id.as_bytes(),
        also,
    ];
    associated(WRAP, &parts)
}

/// The person's public key, which is derived from the master key so that it needs no
/// storage of its own.
fn public_key(master: &Key) -> String {
    let material = derive(master.as_ref(), "riffle.master.keypair.v1");
    let (_, public) = X25519HkdfSha256::derive_keypair(material.as_ref());
    encode(&public.to_bytes())
}

/// The words a recovery key is shown as, and the key back from the words.
fn words_of(recovery: &Key) -> String {
    Mnemonic::from_entropy_in(Language::English, recovery.as_ref())
        .expect("a key is a valid length for a word list")
        .to_string()
}

fn recovery_of(words: &str) -> Result<Key, Problem> {
    let invalid = || Problem::new(Code::CryptoWordsInvalid, "", &[]);
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mnemonic = Mnemonic::parse_in_normalized(Language::English, &words.to_lowercase())
        .map_err(|_| invalid())?;
    let entropy = Zeroizing::new(mnemonic.to_entropy());
    let recovery: [u8; 32] = entropy.as_slice().try_into().map_err(|_| invalid())?;
    Ok(Zeroizing::new(recovery))
}

/// Stretch a passphrase into a key. The passphrase is put in one Unicode form first, so that
/// two keyboards that compose a letter differently give the same key.
fn stretch(passphrase: &str, params: &KdfParams) -> Result<Key, Problem> {
    let malformed = || problem(Code::CryptoMalformed, "kdf_params");
    let within = params.algorithm == "argon2id"
        && params.memory_kib <= MOST_MEMORY_KIB
        && params.iterations <= MOST_ITERATIONS
        && params.parallelism <= MOST_PARALLELISM;
    if !within {
        return Err(malformed());
    }
    let salt = decode(&params.salt, "kdf_params")?;
    let argon = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(32),
    )
    .map_err(|_| malformed())?;
    let passphrase = Zeroizing::new(passphrase.nfkc().collect::<String>());
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, argon)
        .hash_password_into(passphrase.as_bytes(), &salt, key.as_mut())
        .map_err(|_| malformed())?;
    Ok(key)
}

/// Make a new account's keys on its first device.
///
/// The master key and the recovery words stay on the device; the wrapped forms and the
/// public key go to the service.
pub fn new_account(user_id: &str) -> NewAccount {
    let made = (|| {
        let (master, recovery, key_id) = (random_key()?, random_key()?, new_id()?);
        let by_recovery = derive(recovery.as_ref(), "riffle.kek.recovery.v1");
        let keys = AccountKeys {
            wrapped_by_recovery: encode(&seal(
                &by_recovery,
                &belongs("recovery", user_id, &key_id, &[]),
                master.as_ref(),
            )?),
            recovery_wrapped_by_master: encode(&seal(
                &wrapping_key(&master),
                &belongs("master", user_id, &key_id, &[]),
                recovery.as_ref(),
            )?),
            public_key: public_key(&master),
            key_id,
        };
        Ok((encode(master.as_ref()), words_of(&recovery), keys))
    })();
    let (parts, problems) = split(made);
    let (master_key, recovery_words, keys) = match parts {
        Some((master_key, words, keys)) => (Some(master_key), Some(words), Some(keys)),
        None => (None, None, None),
    };
    NewAccount {
        stamp: Stamp::new(None),
        master_key,
        recovery_words,
        keys,
        problems,
    }
}

fn split<T>(result: Result<T, Problem>) -> (Option<T>, Vec<Problem>) {
    match result {
        Ok(value) => (Some(value), Vec::new()),
        Err(problem) => (None, vec![problem]),
    }
}

/// Wrap the master key by what a passkey's pseudo-random function gave for this account.
pub fn wrap_by_prf(
    user_id: &str,
    key_id: &str,
    master_key: &str,
    prf_output: &str,
    credential_id: &str,
) -> Sealed {
    sealed((|| {
        let by_prf = derive(&decode(prf_output, "prf_output")?, PRF_INPUT);
        let belongs = belongs("prf", user_id, key_id, credential_id.as_bytes());
        seal(&by_prf, &belongs, key(master_key, "master_key")?.as_ref())
    })())
}

/// Unlock the master key with a passkey whose pseudo-random function wrapped it.
pub fn unlock_by_prf(
    user_id: &str,
    key_id: &str,
    wrapped: &str,
    prf_output: &str,
    credential_id: &str,
) -> Opened {
    opened((|| {
        let by_prf = derive(&decode(prf_output, "prf_output")?, PRF_INPUT);
        let belongs = belongs("prf", user_id, key_id, credential_id.as_bytes());
        let master = open(
            &by_prf,
            &belongs,
            &decode(wrapped, "wrapped")?,
            "master_key",
        )?;
        Ok(encode(&master))
    })())
}

/// Wrap the master key by a passphrase, stretched with Argon2id and a new salt. A passphrase
/// of fewer than 15 characters or more than 256, counted after its letters are put in one
/// Unicode form, is refused; one already set still unlocks, whatever its length.
pub fn wrap_by_passphrase(
    user_id: &str,
    key_id: &str,
    master_key: &str,
    passphrase: &str,
) -> PassphraseWrap {
    let mut salt = [0; SALT_BYTES];
    let wrapped = random(&mut salt).and_then(|()| {
        let params = KdfParams {
            algorithm: "argon2id".to_owned(),
            memory_kib: MEMORY_KIB,
            iterations: ITERATIONS,
            parallelism: PARALLELISM,
            salt: encode(&salt),
        };
        wrap_by_passphrase_with(user_id, key_id, master_key, passphrase, params)
    });
    let (wrapped, problems) = split(wrapped);
    let (sealed, kdf_params) = wrapped.unzip();
    PassphraseWrap {
        stamp: Stamp::new(None),
        sealed,
        kdf_params,
        problems,
    }
}

/// Wrap by a passphrase with a given stretch, which the tests make a light one.
pub(crate) fn wrap_by_passphrase_with(
    user_id: &str,
    key_id: &str,
    master_key: &str,
    passphrase: &str,
    params: KdfParams,
) -> Result<(String, KdfParams), Problem> {
    let length = passphrase.nfkc().count();
    if !(PASSPHRASE_LEAST..=PASSPHRASE_MOST).contains(&saturate(length)) {
        let params = [
            ("least", PASSPHRASE_LEAST.into()),
            ("most", PASSPHRASE_MOST.into()),
        ];
        return Err(Problem::new(Code::CryptoPassphraseLength, "", &params));
    }
    let by_passphrase = stretch(passphrase, &params)?;
    let belongs = belongs("passphrase", user_id, key_id, &[]);
    let master = key(master_key, "master_key")?;
    Ok((
        encode(&seal(&by_passphrase, &belongs, master.as_ref())?),
        params,
    ))
}

/// Unlock the master key with the passphrase that wrapped it.
pub fn unlock_by_passphrase(
    user_id: &str,
    key_id: &str,
    wrapped: &str,
    kdf_params: &KdfParams,
    passphrase: &str,
) -> Opened {
    opened((|| {
        let by_passphrase = stretch(passphrase, kdf_params)?;
        let belongs = belongs("passphrase", user_id, key_id, &[]);
        let master = open(
            &by_passphrase,
            &belongs,
            &decode(wrapped, "wrapped")?,
            "master_key",
        )?;
        Ok(encode(&master))
    })())
}

/// Unlock the master key with the recovery words.
pub fn unlock_by_recovery(user_id: &str, key_id: &str, wrapped: &str, words: &str) -> Opened {
    opened((|| {
        let by_recovery = derive(recovery_of(words)?.as_ref(), "riffle.kek.recovery.v1");
        let belongs = belongs("recovery", user_id, key_id, &[]);
        let master = open(
            &by_recovery,
            &belongs,
            &decode(wrapped, "wrapped")?,
            "master_key",
        )?;
        Ok(encode(&master))
    })())
}

/// Show the recovery words again on a device that holds the master key.
pub fn recovery_words(
    user_id: &str,
    key_id: &str,
    master_key: &str,
    recovery_wrapped_by_master: &str,
) -> Opened {
    opened((|| {
        let master = key(master_key, "master_key")?;
        let wrapped = decode(recovery_wrapped_by_master, "recovery_wrapped_by_master")?;
        let belongs = belongs("master", user_id, key_id, &[]);
        let recovery = open(&wrapping_key(&master), &belongs, &wrapped, "recovery_key")?;
        let recovery: [u8; 32] = recovery
            .as_slice()
            .try_into()
            .map_err(|_| problem(Code::CryptoMalformed, "recovery_key"))?;
        Ok(words_of(&Zeroizing::new(recovery)))
    })())
}

/// Make a key pair for a device that is asking a signed-in device for the master key.
pub fn new_device_keys() -> DeviceKeys {
    let mut material = Zeroizing::new([0; 32]);
    let made = random(material.as_mut()).map(|()| {
        let (secret, public) = X25519HkdfSha256::derive_keypair(material.as_ref());
        let secret = Zeroizing::new(secret.to_bytes().to_vec());
        (encode(&public.to_bytes()), encode(&secret))
    });
    let (keys, problems) = split(made);
    let (public_key, secret_key) = keys.unzip();
    DeviceKeys {
        stamp: Stamp::new(None),
        public_key,
        secret_key,
        problems,
    }
}

/// What an approval belongs to: the account and the one request it answers.
fn approval_of(user_id: &str, request_id: &str) -> Vec<u8> {
    associated(APPROVAL, &[user_id.as_bytes(), request_id.as_bytes()])
}

/// On a signed-in device, seal the master key to a new device's public key (RFC 9180, with
/// X25519, HKDF-SHA256, and ChaCha20-Poly1305), so that only that device can open it.
pub fn approve_device(
    user_id: &str,
    request_id: &str,
    master_key: &str,
    device_public_key: &str,
) -> Sealed {
    sealed((|| {
        let master = key(master_key, "master_key")?;
        let malformed = |_| problem(Code::CryptoMalformed, "device_public_key");
        let public = decode(device_public_key, "device_public_key")?;
        let public =
            <X25519HkdfSha256 as Kem>::PublicKey::from_bytes(&public).map_err(malformed)?;
        let (encapsulated, ciphertext) =
            hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
                &OpModeS::Base,
                &public,
                APPROVAL.as_bytes(),
                master.as_ref(),
                &approval_of(user_id, request_id),
            )
            .map_err(malformed)?;
        let mut approval = vec![APPROVAL_VERSION];
        approval.extend_from_slice(&encapsulated.to_bytes());
        approval.extend_from_slice(&ciphertext);
        Ok(approval)
    })())
}

/// On the new device, open an approval with the device's own secret key.
pub fn unlock_by_approval(
    user_id: &str,
    request_id: &str,
    approval: &str,
    device_secret_key: &str,
) -> Opened {
    opened((|| {
        let malformed = || problem(Code::CryptoMalformed, "approval");
        let cannot_open = |_| problem(Code::CryptoCannotOpen, "master_key");
        let secret = decode(device_secret_key, "device_secret_key")?;
        let secret = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(&secret)
            .map_err(|_| problem(Code::CryptoMalformed, "device_secret_key"))?;
        let approval = decode(approval, "approval")?;
        let encapsulated_bytes = <X25519HkdfSha256 as Kem>::EncappedKey::size();
        let (version, rest) = approval.split_first().ok_or_else(malformed)?;
        if *version > APPROVAL_VERSION {
            let params = [
                ("what", "sealed".into()),
                ("name", u32::from(*version).into()),
            ];
            return Err(Problem::new(Code::UpdateRequired, "", &params));
        }
        if *version != APPROVAL_VERSION || rest.len() < encapsulated_bytes {
            return Err(malformed());
        }
        let (encapsulated, ciphertext) = rest.split_at(encapsulated_bytes);
        let encapsulated = <X25519HkdfSha256 as Kem>::EncappedKey::from_bytes(encapsulated)
            .map_err(|_| malformed())?;
        let master = hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
            &OpModeR::Base,
            &secret,
            &encapsulated,
            APPROVAL.as_bytes(),
            ciphertext,
            &approval_of(user_id, request_id),
        )
        .map(Zeroizing::new)
        .map_err(cannot_open)?;
        Ok(encode(&master))
    })())
}

/// Make a new key for a space's rows, wrapped by the master key.
///
/// The first call makes a space's first key. A later call rotates it: new writes use the
/// new key, and rows under an older key are read by its id until they are written again.
pub fn new_space_key(space_id: &str, master_key: &str) -> NewSpaceKey {
    let made = (|| {
        let master = key(master_key, "master_key")?;
        let (space_key, key_id) = (random_key()?, new_id()?);
        let belongs = belongs("space", space_id, &key_id, &[]);
        let wrapped = seal(&wrapping_key(&master), &belongs, space_key.as_ref())?;
        let space_key = SpaceKey {
            key: encode(space_key.as_ref()),
            key_id,
        };
        Ok((space_key, encode(&wrapped)))
    })();
    let (made, problems) = split(made);
    let (key, wrapped_by_master) = made.unzip();
    NewSpaceKey {
        stamp: Stamp::new(None),
        key,
        wrapped_by_master,
        problems,
    }
}

/// Unwrap a space's key with the master key.
pub fn unwrap_space_key(space_id: &str, key_id: &str, master_key: &str, wrapped: &str) -> Opened {
    opened((|| {
        let master = key(master_key, "master_key")?;
        let belongs = belongs("space", space_id, key_id, &[]);
        let wrapped = decode(wrapped, "wrapped")?;
        let space_key = open(&wrapping_key(&master), &belongs, &wrapped, "space_key")?;
        Ok(encode(&space_key))
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::hex;

    /// Test case 1 of RFC 5869, which this crate's derivation must be able to reproduce
    /// with the same library call.
    #[test]
    fn the_derivation_gives_the_published_example() {
        let salt = hex("000102030405060708090a0b0c");
        let mut output = [0; 42];
        Hkdf::<Sha256>::new(Some(&salt), &[0x0b; 22])
            .expand(&hex("f0f1f2f3f4f5f6f7f8f9"), &mut output)
            .unwrap();
        let expected = "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf\
                        34007208d5b887185865";
        assert_eq!(output.to_vec(), hex(expected));
    }

    /// The Argon2id example of RFC 9106, section 5.3.
    #[test]
    fn the_stretch_gives_the_published_example() {
        let params = argon2::ParamsBuilder::new()
            .m_cost(32)
            .t_cost(3)
            .p_cost(4)
            .data(argon2::AssociatedData::new(&[4; 12]).unwrap())
            .build()
            .unwrap();
        let mut output = [0; 32];
        Argon2::new_with_secret(&[3; 8], Algorithm::Argon2id, Version::V0x13, params)
            .unwrap()
            .hash_password_into(&[1; 32], &[2; 16], &mut output)
            .unwrap();
        let expected = "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659";
        assert_eq!(output.to_vec(), hex(expected));
    }

    #[test]
    fn a_passphrase_is_the_same_key_however_its_letters_were_composed() {
        let params = light();
        let composed = stretch("caf\u{e9}", &params).unwrap();
        let decomposed = stretch("cafe\u{301}", &params).unwrap();
        assert_eq!(composed, decomposed);
        assert_ne!(composed, stretch("cafe", &params).unwrap());
    }

    #[test]
    fn a_new_passphrase_has_from_15_to_256_characters_in_one_unicode_form() {
        let master = encode(&[7; 32]);
        let wrap = |passphrase: &str| {
            wrap_by_passphrase_with("user", "key", &master, passphrase, light()).map(|_| ())
        };
        // Fifteen code points, but fourteen characters once the accent joins its letter.
        let short = "cafe\u{301} au lait 4";
        assert_eq!(wrap(short).unwrap_err().code, "crypto.passphrase_length");
        assert_eq!(wrap("caf\u{e9} au lait, 4"), Ok(()));
        assert_eq!(wrap(&"x".repeat(256)), Ok(()));
        assert_eq!(
            wrap(&"x".repeat(257)).unwrap_err().code,
            "crypto.passphrase_length"
        );
    }

    #[test]
    fn a_stretch_that_would_exhaust_a_device_is_refused() {
        let heavy = KdfParams {
            memory_kib: MOST_MEMORY_KIB + 1,
            ..light()
        };
        assert_eq!(stretch("x", &heavy).unwrap_err().code, "crypto.malformed");
        let other = KdfParams {
            algorithm: "scrypt".to_owned(),
            ..light()
        };
        assert_eq!(stretch("x", &other).unwrap_err().code, "crypto.malformed");
    }

    #[test]
    fn recovery_words_are_read_whatever_their_spacing_and_case() {
        let recovery = Zeroizing::new([9; 32]);
        let words = words_of(&recovery);
        assert_eq!(words.split(' ').count(), 24);
        let untidy = format!("  {}\n", words.to_uppercase().replace(' ', "   "));
        assert_eq!(recovery_of(&untidy).unwrap(), recovery);
        let wrong = words.replacen(words.split(' ').next().unwrap(), "zoo", 1);
        assert_eq!(
            recovery_of(&wrong).unwrap_err().code,
            "crypto.words_invalid"
        );
        assert_eq!(
            recovery_of("zoo zoo").unwrap_err().code,
            "crypto.words_invalid"
        );
    }

    /// A stretch light enough for a test to run many times.
    pub(crate) fn light() -> KdfParams {
        KdfParams {
            algorithm: "argon2id".to_owned(),
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
            salt: encode(&[5; SALT_BYTES]),
        }
    }
}
