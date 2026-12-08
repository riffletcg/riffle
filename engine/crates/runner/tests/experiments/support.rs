//! What every kind of experiment's tests share: the examples, read from their files and
//! changed, and the rows of a run's results.

use std::fs;
use std::path::{Path, PathBuf};

pub use riffle_engine::Problem;
pub use riffle_engine_runner::definition::Kind;
pub use riffle_engine_runner::files::{ESTIMATES, EXPERIMENT, Made, read, write};
pub use riffle_engine_runner::record::{LICENSE, RECORD, sha256};
pub use riffle_engine_runner::{Experiment, Inputs, Results, Row, run};
pub use serde_json::{Value, json};

pub const THREADS: usize = 4;

pub fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts")
}

pub fn example(name: &str) -> (Experiment, Inputs) {
    read(&contracts().join("examples").join(name)).expect("the example reads")
}

/// A folder of this test's own, empty.
pub fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    folder
}

pub fn made(threads: usize) -> Made {
    Made {
        started: 1_796_169_600,
        ended: 1_796_169_601,
        threads,
    }
}

pub fn rows<'a>(results: &'a Results, statistic: &str, subject: &str) -> Vec<&'a Row> {
    results
        .rows
        .iter()
        .filter(|row| row.statistic == statistic && row.subject == subject)
        .collect()
}

pub fn values(rows: &[&Row]) -> Vec<Option<f64>> {
    rows.iter().map(|row| row.value).collect()
}

/// A change to an example before it is read: to its definition, and to what it reads.
pub type Change<'a> = &'a dyn Fn(&mut Value, &mut Inputs);

/// An example with a change made to it, read.
pub fn read_changed(
    name: &str,
    games: u64,
    change: Change,
) -> Result<(Experiment, Inputs), Problem> {
    let (experiment, mut inputs) = example(name);
    let mut definition = serde_json::to_value(&experiment).expect("a definition is JSON");
    definition["games"] = json!(games);
    change(&mut definition, &mut inputs);
    Ok((Experiment::read(&definition.to_string())?, inputs))
}

/// An example with a change made to it, run.
pub fn changed(name: &str, games: u64, change: Change) -> Result<Results, Problem> {
    let (experiment, inputs) = read_changed(name, games, change)?;
    run(&experiment, &inputs, THREADS)
}
