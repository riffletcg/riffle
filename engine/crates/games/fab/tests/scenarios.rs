//! Every Flesh and Blood scenario in the behaviours release passes, and every behaviour's
//! status is true.

use std::collections::BTreeSet;
use std::path::PathBuf;

use riffle_engine::language::Status;
use riffle_engine::library::Library;
use riffle_engine_fab::scenario::Scenario;

fn release() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/fab")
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
fn report(what: &str, checks: Vec<(String, Option<String>)>) {
    let failed = checks
        .iter()
        .filter(|(_, problem)| problem.is_some())
        .count();
    for (check, problem) in &checks {
        println!("{} {check}", if problem.is_none() { "✓" } else { "✗" });
        if let Some(problem) = problem {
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
            scenario.run(&library).err(),
        )
    });
    report("scenarios", checks.collect());
}

#[test]
fn a_behaviour_is_tested_exactly_when_a_scenario_that_exists_uses_it() {
    let library = Library::read(&release()).expect("the behaviours release reads");
    let scenarios = scenarios();
    let known: BTreeSet<&str> = scenarios
        .iter()
        .map(|scenario| scenario.name.as_str())
        .collect();
    let checks = library.documents().map(|document| {
        let unknown = document
            .tests
            .iter()
            .find(|test| !known.contains(test.as_str()));
        let expected = if document.tests.is_empty() {
            Status::Executes
        } else {
            Status::Tested
        };
        let problem = match unknown {
            Some(test) => Some(format!(
                "it names the scenario {test}, which does not exist"
            )),
            None => (document.status != expected).then(|| {
                format!(
                    "expected the status {}; it is {}",
                    expected.as_str(),
                    document.status.as_str()
                )
            }),
        };
        let line = format!(
            "{} is {} by {} scenarios",
            document.item_id,
            document.status.as_str(),
            document.tests.len()
        );
        (line, problem)
    });
    report("behaviours", checks.collect());
}

#[test]
fn a_scenario_that_expects_the_wrong_state_fails() {
    let library = Library::read(&release()).expect("the behaviours release reads");
    let text = std::fs::read_to_string(release().join("scenarios/fab-dominate.json")).unwrap();
    let wrong = Scenario::read(&text.replace("37\n", "36\n")).expect("the changed scenario reads");
    assert_eq!(
        wrong.run(&library),
        Err("step 8: life is [40, 37], not [40, 36]".to_owned())
    );
}
