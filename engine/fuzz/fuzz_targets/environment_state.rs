//! Any bytes as an action and a game's state, checked by
//! [`riffle_engine_fuzz::environment_state`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_engine_fuzz::environment_state(data));
