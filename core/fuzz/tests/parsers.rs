//! Every parser has a fuzz target, and every target is declared, written, seeded, and
//! replayed (ADR 0051).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use riffle_core_fuzz::{PARSERS, TARGETS};

fn here(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn names_in(folder: &str, suffix: &str) -> BTreeSet<String> {
    fs::read_dir(here(folder))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter_map(|name| name.strip_suffix(suffix).map(str::to_owned))
        .collect()
}

#[test]
fn the_parsers_and_the_targets_are_one_list() {
    let targets: BTreeSet<String> = TARGETS.iter().map(|(name, _)| (*name).to_owned()).collect();
    let covered: BTreeSet<String> = PARSERS
        .iter()
        .map(|(_, target)| (*target).to_owned())
        .collect();
    assert_eq!(
        covered, targets,
        "a parser without a target, or a target with no parser"
    );

    let manifest = fs::read_to_string(here("Cargo.toml")).unwrap();
    let declared: BTreeSet<String> = manifest
        .lines()
        .filter_map(|line| line.strip_prefix("name = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .filter(|name| *name != "riffle-core-fuzz")
        .map(str::to_owned)
        .collect();
    assert_eq!(declared, targets, "the targets in Cargo.toml");
    assert_eq!(
        names_in("fuzz_targets", ".rs"),
        targets,
        "the files in fuzz_targets/"
    );
    assert_eq!(names_in("corpus", ""), targets, "the folders in corpus/");
}

#[test]
fn no_parser_is_listed_twice() {
    let parsers: BTreeSet<&str> = PARSERS.iter().map(|(parser, _)| *parser).collect();
    assert_eq!(parsers.len(), PARSERS.len());
}
