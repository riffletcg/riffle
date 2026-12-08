//! Any bytes as the text of a key, a wrapped key, a ciphertext, or recovery words, checked by [`riffle_core_fuzz::crypto_text`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::crypto_text(data));
