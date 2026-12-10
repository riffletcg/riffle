//! Any bytes as a card and its rules text, checked by [`riffle_engine_fuzz::rules_text`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_engine_fuzz::rules_text(data));
