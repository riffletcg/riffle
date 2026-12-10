//! Any bytes as a mana cost, checked by [`riffle_engine_fuzz::mana_cost`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_engine_fuzz::mana_cost(data));
