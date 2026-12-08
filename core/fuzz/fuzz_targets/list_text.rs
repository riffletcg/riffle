//! Any bytes as list text, for the game its first byte picks, checked by [`riffle_core_fuzz::list_text`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::list_text(data));
