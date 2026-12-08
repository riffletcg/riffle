# riffle-core-crypto

The cryptography of private data, one implementation for every client (ADR 0054).

A person's master key is made on their first device and leaves it only wrapped: by a key from a passkey, by the recovery key, or by a passphrase. A space's key, wrapped by the master key, encrypts the space's rows, and each ciphertext is bound to its row's space, id, and version, so it opens nowhere else. The service holds wrapped keys and ciphertext and can read neither.

Nothing here is a cipher written for Riffle: rows and wrapped keys are sealed with XChaCha20-Poly1305, a passphrase is stretched with Argon2id, keys are derived with HKDF-SHA256, and a new device is sent the master key by RFC 9180's hybrid encryption over X25519. The forms are written out in `core/contracts/crypto/README.md`.

The crate owns no storage and no network, and has no unsafe code. It asks its host for one thing, randomness, from the operating system or, in a browser, from the browser.

## Use

- `new_account`, `wrap_by_prf`, `wrap_by_passphrase`, and `recovery_words` make and wrap the master key; `unlock_by_prf`, `unlock_by_passphrase`, `unlock_by_recovery`, and `unlock_by_approval` open it. `PRF_INPUT` is what every client asks a passkey for, and a new passphrase must have from 15 to 256 characters.
- `new_device_keys` and `approve_device` send the master key to a new device.
- `new_space_key` makes a space's key, and makes another to rotate it; `unwrap_space_key` opens one.
- `encrypt_row` and `decrypt_row` seal and open a row; `encrypt_asset` and `decrypt_asset` a file kept with the rows.

A stored passphrase stretch asks at most 1 GiB, 64 passes, and 16 lanes of a device, so a wrong record cannot exhaust it.

## Tests

`tests/keys.rs` runs each way of wrapping and opening, and `tests/rows.rs` checks that a sealed row opens in its place and in no other, and that no text opens as a forgery. The unit tests hold the primitives to their published examples (RFC 5869, RFC 9106, the XChaCha20-Poly1305 draft). `cargo run -p riffle-core-crypto --example vectors` writes the contract's vectors.
