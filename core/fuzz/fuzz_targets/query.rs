//! Any bytes as search text, for the game its first byte picks, checked by [`riffle_core_fuzz::query`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::query(data));
