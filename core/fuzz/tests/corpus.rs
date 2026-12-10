//! Every input in the committed corpus, through the check its fuzz target makes, so a
//! stable toolchain keeps what the fuzzers found.

use std::fs;
use std::path::Path;

use riffle_core_fuzz::TARGETS;

#[test]
fn every_target_passes_every_input_in_its_corpus() {
    for (target, check) in TARGETS {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("corpus")
            .join(target);
        let mut inputs: Vec<_> = fs::read_dir(&folder)
            .unwrap_or_else(|_| panic!("{target} has a corpus"))
            .map(|entry| entry.unwrap().path())
            .collect();
        inputs.sort();
        assert!(!inputs.is_empty(), "{target}'s corpus is empty");
        for input in inputs {
            // Shown only when a check fails, to name the input that failed it.
            println!("{}", input.display());
            check(&fs::read(&input).unwrap());
        }
    }
}
