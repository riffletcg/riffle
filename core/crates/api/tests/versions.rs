//! Every result names this crate's version as the core's, so every crate of the core, and
//! the bindings that ship it, must carry the same version. The workspace holds products with
//! versions of their own, so the core's crates cannot take theirs from it.

use std::fs;
use std::path::Path;

#[test]
fn every_crate_of_the_core_has_the_version_results_name() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let crates = fs::read_dir(core.join("crates")).unwrap();
    let mut manifests: Vec<_> = crates.map(|found| found.unwrap().path()).collect();
    manifests.push(core.join("bindings"));
    let expected = format!("version = \"{}\"", riffle_core_api::VERSION);
    for manifest in manifests {
        let text = fs::read_to_string(manifest.join("Cargo.toml")).unwrap();
        let version = text.lines().find(|line| line.starts_with("version = "));
        assert_eq!(version, Some(expected.as_str()), "{}", manifest.display());
    }
}
