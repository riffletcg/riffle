//! Games a second: goldfish and matchup games of Magic and Flesh and Blood, each played
//! on one thread and on every thread the machine has.
//!
//! Every case is an example experiment from `engine/contracts/examples`, with its fixed
//! seed, so each iteration plays the same games. A matchup is played by two `random`
//! players, so that it measures the rules rather than a search's playouts. One iteration
//! is one call to [`play`], which reads the releases and the lists and then plays the
//! games, as `riffle-experiment run` does; the estimates are left out. Criterion reports
//! each case's rate as elements a second, and an element is a game.
//!
//! `cargo bench -p riffle-engine-runner` runs it. To compare two states of the engine on
//! one machine, run the older with `-- --save-baseline before` and the newer with
//! `-- --baseline before`: a case slower by more than [`NOISE`], beyond chance, is reported
//! as "Performance has regressed". `baseline.json` beside this file records the rates of
//! the reference machine.

use std::hint::black_box;
use std::path::Path;
use std::time::Duration;

use criterion::{
    BenchmarkId, Criterion, SamplingMode, Throughput, criterion_group, criterion_main,
};
use riffle_engine_runner::files::read;
use riffle_engine_runner::{Experiment, Inputs, play};
use serde_json::json;

/// The change in a case's time that counts as noise rather than a regression. Shared
/// runners vary by a few per cent from run to run, and the regression this benchmark was
/// built to trace was 6 per cent.
const NOISE: f64 = 0.05;

/// Each case: its name, the example it plays, and the games one iteration plays.
const CASES: [(&str, &str, u64); 4] = [
    ("mtg goldfish", "goldfish.json", 2_000),
    ("fab goldfish", "fab-goldfish.json", 2_000),
    ("mtg matchup", "matchup.json", 200),
    ("fab matchup", "fab-matchup.json", 200),
];

/// An example experiment set to play `games` games, with any matchup played by two
/// `random` players.
fn example(name: &str, games: u64) -> (Experiment, Inputs) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../contracts/examples")
        .join(name);
    let (experiment, inputs) = read(&path).expect("the example reads");
    let mut definition = serde_json::to_value(&experiment).expect("a definition is JSON");
    definition["games"] = json!(games);
    if definition["run"]["kind"] == "matchup" {
        let random = json!({"name": "random", "version": "1"});
        definition["run"]["policies"] = json!([random, random]);
    }
    let experiment = Experiment::read(&definition.to_string()).expect("the definition reads");
    (experiment, inputs)
}

fn games(criterion: &mut Criterion) {
    let every = std::thread::available_parallelism().map_or(1, usize::from);
    let mut group = criterion.benchmark_group("games");
    group
        .sampling_mode(SamplingMode::Flat)
        .sample_size(10)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(7))
        .noise_threshold(NOISE);
    for (case, name, games) in CASES {
        let (experiment, inputs) = example(name, games);
        group.throughput(Throughput::Elements(games));
        for (threads, label) in [(1, "one thread"), (every, "all threads")] {
            group.bench_function(BenchmarkId::new(case, label), |bench| {
                bench.iter(|| black_box(play(&experiment, &inputs, threads).expect("it plays")));
            });
        }
    }
    group.finish();
}

criterion_group!(benches, games);
criterion_main!(benches);
