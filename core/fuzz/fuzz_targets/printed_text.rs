//! Any bytes as the lines of text a reader found on a card, checked by [`riffle_core_fuzz::printed_text`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::printed_text(data));
