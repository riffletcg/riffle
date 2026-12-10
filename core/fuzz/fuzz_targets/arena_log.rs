//! Any bytes as a Magic: The Gathering Arena log, checked by [`riffle_core_fuzz::arena_log`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::arena_log(data));
