//! One check of a game's scenarios: every scenario in its release passes, and every
//! behaviour's status says truly whether a scenario tests it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use riffle_engine::language::Status;
use riffle_engine::scenario::{Scenario, Script};

use crate::{folder, release};

/// Every scenario in a game's release, each from a file named for it.
pub fn read<G: Script>(game: &str) -> Vec<Scenario<G>> {
    let listed =
        std::fs::read_dir(folder(game).join("scenarios")).expect("the scenarios folder is there");
    let mut paths: Vec<PathBuf> = listed.map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let read = |path: &PathBuf| {
        let scenario = Scenario::<G>::read(&std::fs::read_to_string(path).unwrap())
            .unwrap_or_else(|problem| panic!("{}: {problem}", path.display()));
        assert_eq!(
            path.file_stem().unwrap().to_str(),
            Some(scenario.name.as_str()),
            "a scenario's file is named for it"
        );
        scenario
    };
    paths.iter().map(read).collect()
}

/// Run every scenario in a game's release and check every behaviour's status: it is
/// tested when it names a scenario, every scenario it names exists, and it executes
/// otherwise. Print a line for each, and fail if any fails.
pub fn check<G: Script>(game: &str) {
    let library = release(game);
    let scenarios = read::<G>(game);
    let ran = scenarios.iter().map(|scenario| {
        let rules = scenario.rules.join(", ");
        let line = format!("{} (rules {rules}): {}", scenario.name, scenario.about);
        (line, scenario.run(library))
    });
    let failed = report("scenarios", ran.collect());
    let known: BTreeSet<&str> = scenarios
        .iter()
        .map(|scenario| scenario.name.as_str())
        .collect();
    let statuses = library.documents().map(|document| {
        let unknown = document
            .tests
            .iter()
            .filter(|test| !known.contains(test.as_str()));
        let mut problems: Vec<String> = unknown
            .map(|test| format!("it names the scenario {test}, which does not exist"))
            .collect();
        let expected = if document.tests.is_empty() {
            Status::Executes
        } else {
            Status::Tested
        };
        if document.status != expected {
            problems.push(format!(
                "expected the status {}; it is {}",
                expected.as_str(),
                document.status.as_str()
            ));
        }
        let line = format!(
            "{} is {} by {} scenarios",
            document.item_id,
            document.status.as_str(),
            document.tests.len()
        );
        (line, problems)
    });
    let failed = failed + report("behaviours", statuses.collect());
    assert_eq!(failed, 0, "{failed} checks failed");
}

/// What a scenario of a game's release finds wrong once `from` in its text is replaced by
/// `to`: for a test that a scenario expecting the wrong state fails.
pub fn spoilt<G: Script>(game: &str, name: &str, from: &str, to: &str) -> Vec<String> {
    let path = folder(game).join("scenarios").join(format!("{name}.json"));
    let text = std::fs::read_to_string(path).expect("the scenario is there");
    let scenario = Scenario::<G>::read(&text.replace(from, to));
    scenario
        .expect("the changed scenario reads")
        .run(release(game))
}

/// Print one line for each check, with its problems beneath it, and a line of totals.
/// Returns how many failed.
fn report(what: &str, checks: Vec<(String, Vec<String>)>) -> usize {
    let failed = checks
        .iter()
        .filter(|(_, problems)| !problems.is_empty())
        .count();
    for (check, problems) in &checks {
        println!("{} {check}", if problems.is_empty() { "✓" } else { "✗" });
        for problem in problems {
            println!("    {problem}");
        }
    }
    println!("{what}: {} passed, {failed} failed", checks.len() - failed);
    failed
}
