//! Every scenario in the behaviours release passes, and every behaviour's status is true.

use std::collections::BTreeSet;
use std::path::PathBuf;

use riffle_engine::language::Status;
use riffle_engine_mtg::Library;
use riffle_engine_mtg::scenario::Scenario;

fn release() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/mtg")
}

fn scenarios() -> Vec<Scenario> {
    let folder = release().join("scenarios");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&folder)
        .expect("the scenarios folder is there")
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    let read = |path: &PathBuf| {
        let scenario = Scenario::read(&std::fs::read_to_string(path).unwrap())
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

/// Print one line for each check and fail if any check did.
fn report(what: &str, checks: Vec<(String, Vec<String>)>) {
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
    assert_eq!(failed, 0, "{failed} of {} failed", checks.len());
}

#[test]
fn every_scenario_ends_in_the_state_the_rules_give() {
    let library = Library::read(&release()).expect("the behaviours release reads");
    let checks = scenarios().into_iter().map(|scenario| {
        let rules = scenario.rules.join(", ");
        (
            format!("{} (rules {rules}): {}", scenario.name, scenario.about),
            scenario.run(&library),
        )
    });
    report("scenarios", checks.collect());
}

#[test]
fn a_behaviour_is_tested_exactly_when_a_scenario_that_exists_uses_it() {
    let library = Library::read(&release()).expect("the behaviours release reads");
    let known: BTreeSet<String> = scenarios()
        .into_iter()
        .map(|scenario| scenario.name)
        .collect();
    let checks = library.documents().map(|document| {
        let mut problems = Vec::new();
        for test in document.tests.iter().filter(|test| !known.contains(*test)) {
            problems.push(format!(
                "it names the scenario {test}, which does not exist"
            ));
        }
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
        (
            format!(
                "{} is {} by {} scenarios",
                document.item_id,
                document.status.as_str(),
                document.tests.len()
            ),
            problems,
        )
    });
    report("behaviours", checks.collect());
}

#[test]
fn a_scenario_that_expects_the_wrong_state_fails() {
    let library = Library::read(&release()).expect("the behaviours release reads");
    let text =
        std::fs::read_to_string(release().join("scenarios/two-damage-doublers.json")).unwrap();
    let wrong = Scenario::read(&text.replace("8\n", "14\n")).expect("the changed scenario reads");
    let problems = wrong.run(&library);
    assert_eq!(
        problems,
        ["step 3: expected the life totals to be [20, 14]; it is [20, 8]"]
    );
}
