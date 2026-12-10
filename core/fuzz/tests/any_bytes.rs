//! Random bytes through every target's check, so the stable toolchain also searches a
//! little past the committed corpus.

use proptest::prelude::*;
use riffle_core_fuzz::TARGETS;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn every_target_answers_any_bytes(data in prop::collection::vec(any::<u8>(), 0..256)) {
        for (_, check) in TARGETS {
            check(&data);
        }
    }
}
