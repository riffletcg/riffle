# The cryptography of private data

How a person's keys are made and wrapped, and how a row is encrypted, written out so that any client and any later version of the core reads what another wrote. The implementation is the `riffle-core-crypto` crate, and every client calls it through the bindings. No client implements any of this itself.

The service stores wrapped keys and ciphertext. It never holds a key in the clear, so it cannot read a private row, and destroying an account's wrapped keys makes every copy of its ciphertext unreadable, a restored backup included.

## Text

Keys, wrapped keys, and ciphertexts cross between the core and its hosts as text: base64url without padding (RFC 4648, section 5). An identifier is whatever text the service gave; the core uses its UTF-8 bytes as they are.

## Algorithms

| For | Algorithm |
| --- | --- |
| Sealing a key or a row | XChaCha20-Poly1305, with a 256-bit key and a random 192-bit nonce |
| Deriving one key from another | HKDF-SHA256 (RFC 5869), with no salt, and the purpose as its `info` |
| Stretching a passphrase | Argon2id, version 1.3 (RFC 9106), to 32 bytes |
| Sending the master key to a new device | HPKE (RFC 9180) in base mode: X25519 with HKDF-SHA256, HKDF-SHA256, and ChaCha20-Poly1305 |
| The recovery key as words | The English word list of BIP 39: 24 words for 256 bits |

Randomness comes from the operating system, or from the browser in a browser.

## The sealed form

Everything sealed with a symmetric key has one form:

| Bytes | What |
| --- | --- |
| 1 | The version of the form, which is `1` |
| 24 | The nonce |
| the rest | XChaCha20-Poly1305's ciphertext, which ends with its 16-byte tag |

A form whose version is higher than this core writes gives `update_required`, with `what` as `sealed`. Anything else that cannot be read gives `crypto.malformed`, and a form that is read and does not open gives `crypto.cannot_open`.

## Associated data

What a sealed form belongs to is its associated data, so a form moved to another place does not open there. Associated data is a label's UTF-8 bytes, then each part behind its length as four little-endian bytes.

| Sealed | Label | Parts |
| --- | --- | --- |
| A wrapped key | `riffle.wrap.v1` | the purpose, the owner's id, the key's id, and one more part that is empty except where the table below says |
| A row | `riffle.row.v1` | the space's id, the row's id, and the row's version as eight little-endian bytes |
| A file kept with the rows | `riffle.asset.v1` | the space's id and the file's id |
| An approval | `riffle.approval.v1` | the account's id and the request's id |

## Keys

A person has a **master key** of 32 random bytes, made on their first device by `new_account`, with a **recovery key** of 32 random bytes. The account's `key_id` is a random UUID that names this pair. Each line below is one sealed form.

| What is wrapped | By the key | Purpose | Owner | Last part |
| --- | --- | --- | --- | --- |
| The master key (`wrapped_by_recovery`) | HKDF of the recovery key, `riffle.kek.recovery.v1` | `recovery` | account | empty |
| The recovery key (`recovery_wrapped_by_master`) | HKDF of the master key, `riffle.master.wrap.v1` | `master` | account | empty |
| The master key, for a passkey | HKDF of the passkey's PRF output, `riffle.kek.prf.v1` | `prf` | account | the credential's id |
| The master key, for a passphrase | Argon2id of the passphrase | `passphrase` | account | empty |
| A space's key | HKDF of the master key, `riffle.master.wrap.v1` | `space` | space | empty |

Every client asks a passkey's pseudo-random function for the same input, the UTF-8 bytes of `riffle.kek.prf.v1`, so that a passkey made on one client unlocks on every other; the same text names the key derived from the output. It is defined once, as the core's `prf_input()`, which every client reads rather than keeping a copy. A new input would be a new version, `riffle.kek.prf.v2`, with the master key wrapped again under it.

The recovery key is shown to the person once as 24 words. Words are read whatever their case and the white space between them.

A passphrase is put in Unicode's NFKC form before it is stretched, so that two keyboards that compose a letter differently give one key. A new passphrase must have from 15 to 256 characters, counted in that form, with no rule about which characters: 15 is the least NIST SP 800-63B-4 allows for a password used alone, as this one is, and the wrapped key it guards could be attacked offline. Anything else is refused with `crypto.passphrase_length`, and nothing is wrapped. A passphrase set before the rule still unlocks. How it was stretched is stored beside the wrapped key as `kdf_params`: the algorithm (`argon2id`), the memory in kibibytes, the iterations, the parallelism, and a 16-byte random salt. A new wrap uses 64 MiB, 3 iterations, and 4 lanes. A stored stretch that asks for more than 1 GiB, 64 iterations, or 16 lanes is refused as malformed, so that a wrong record cannot exhaust a device.

The person's **public key** is the X25519 public key that HPKE's `DeriveKeyPair` gives for HKDF of the master key with `riffle.master.keypair.v1`. It needs no storage of its own.

## Approving a new device

A new device makes a key pair with `new_device_keys` and shows its public key to a device that is signed in. That device seals the master key to it with `approve_device`: HPKE's single-shot seal, with `riffle.approval.v1` as `info`, and the associated data of the table above. The approval is one byte for the version of the form, which is `1`, then the 32-byte encapsulated key, then the ciphertext. Only the new device's secret key opens it, and only for the same account and request.

## A space's keys

`new_space_key` makes a key of 32 random bytes with a random UUID as its `key_id`, and wraps it by the master key. A row's ciphertext travels with the `key_id` it was sealed under.

Rotating a space's key is making another one. New writes use the new key, and a row under an older key is read by its `key_id` until it is written again. A device keeps every key of the space it has been given.

## A row

A row's contents are the UTF-8 text of a JSON object, sealed under one of the space's keys, with the row's place as its associated data: the space, the row's id, and the version the row will have once the change is accepted. A ciphertext does not open as another row, in another space, or as another version of the same row.

## Vectors

`vectors.jsonl` holds sealed forms and what each must open to. Every vector has a `name`, the `function` that opens it, the function's `arguments` by name, and `expected`, which is an `opened` result of `results/schema.json` without its stamp. Some of them must not open, and say why.

The keys, words, and passphrases in the vectors were made for the vectors and protect nothing.

The file was written by `cargo run -p riffle-core-crypto --example vectors`. Keys and nonces are random, so running it again writes different forms that say the same thing. The file that is kept is the record of what this version of the core wrote: a later version must still open every line. A new form gets a new version byte, new vectors beside these, and a line in `core/CHANGELOG.md`.

Each binding's tests also seal an account's keys by every method, and a row, and write them as vectors to `target/contracts/sealed/`. Every binding opens every file it finds there, so what one language sealed is opened by the others.
