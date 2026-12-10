//! Any bytes as a behaviour document, checked by [`riffle_engine_fuzz::behaviour_document`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_engine_fuzz::behaviour_document(data));
