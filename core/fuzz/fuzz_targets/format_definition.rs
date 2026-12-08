//! Any bytes as a format definition, checked by [`riffle_core_fuzz::format_definition`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::format_definition(data));
