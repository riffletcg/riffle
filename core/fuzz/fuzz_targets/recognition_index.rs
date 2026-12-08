//! Any bytes as a recognition index file, checked by [`riffle_core_fuzz::recognition_index`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::recognition_index(data));
