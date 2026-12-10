//! Any bytes as what the service sends a device: a checkpoint or the answers to its changes, checked by [`riffle_core_fuzz::sync_payloads`].

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| riffle_core_fuzz::sync_payloads(data));
