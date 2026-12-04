//! `riffle-experiment`: run an experiment file and write its run folder; and, for a matchup,
//! write the decks Forge reads and compare its games with Forge's.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use std::path::PathBuf;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    use riffle_engine_runner::definition::Kind;
    use riffle_engine_runner::files::{Made, read, write};
    use riffle_engine_runner::{forge, play};

    const USAGE: &str = "usage: riffle-experiment run <experiment.json> --out <folder> [--threads <number>]
       riffle-experiment forge-decks <matchup.json> --out <folder>
       riffle-experiment forge <matchup.json> --log <forge.log> --out <folder> [--threads <number>]";

    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    };
    let go = || -> Result<bool, String> {
        let mut arguments = std::env::args().skip(1);
        let (mut definition, mut out, mut threads, mut log) = (None, None, None, None);
        let command = arguments.next().unwrap_or_default();
        if !matches!(command.as_str(), "run" | "forge-decks" | "forge") {
            return Err(USAGE.to_owned());
        }
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--out" => out = arguments.next().map(PathBuf::from),
                "--log" => log = arguments.next().map(PathBuf::from),
                "--threads" => {
                    threads = arguments
                        .next()
                        .and_then(|number| number.parse::<usize>().ok())
                }
                _ if definition.is_none() => definition = Some(PathBuf::from(argument)),
                _ => return Err(USAGE.to_owned()),
            }
        }
        let (Some(definition), Some(out)) = (definition, out) else {
            return Err(USAGE.to_owned());
        };
        let available = std::thread::available_parallelism().map_or(1, usize::from);
        let threads = threads.unwrap_or(available).max(1);
        let (experiment, inputs) = read(&definition)?;
        let matchup = match &experiment.run {
            Kind::Matchup(matchup) => Some(matchup),
            _ => None,
        };
        if command != "run" && matchup.is_none() {
            return Err(format!(
                "{command} takes a matchup, and {} is not one",
                definition.display()
            ));
        }
        if command == "forge-decks" {
            let name = |path: &str| {
                PathBuf::from(path)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            };
            let lists = [
                (&experiment.list, &inputs.list),
                (
                    &matchup.expect("a matchup").opponent,
                    inputs.opponent.as_ref().expect("read"),
                ),
            ];
            std::fs::create_dir_all(&out).map_err(|error| format!("{}: {error}", out.display()))?;
            for (seat, (path, list)) in lists.into_iter().enumerate() {
                let stem = name(path).unwrap_or_else(|| format!("seat-{}", seat + 1));
                let file = out.join(format!("{}-{stem}.dck", seat + 1));
                std::fs::write(&file, forge::deck(&experiment.game, &stem, list))
                    .map_err(|error| format!("{}: {error}", file.display()))?;
                println!("wrote {}", file.display());
            }
            return Ok(true);
        }
        let forge_log = match (command.as_str(), &log) {
            ("forge", Some(log)) => Some(
                std::fs::read_to_string(log)
                    .map_err(|error| format!("{}: {error}", log.display()))?,
            ),
            ("forge", None) => return Err(USAGE.to_owned()),
            _ => None,
        };
        let (started, clock) = (now(), Instant::now());
        let played = play(&experiment, &inputs, threads).map_err(|problem| problem.to_string())?;
        let playing = clock.elapsed().as_secs_f64();
        let results = played
            .estimate(threads)
            .map_err(|problem| problem.to_string())?;
        let seconds = clock.elapsed().as_secs_f64();
        let id = write(
            &results,
            &out,
            &Made {
                started,
                ended: now(),
                threads,
            },
        )?;

        for row in results.rows.iter().filter(|row| row.within == Some(false)) {
            let exact = row.exact_value.unwrap_or(f64::NAN);
            println!("✗ {}; the exact value is {exact:.5}", row.sentence());
        }
        let checks = &results.about.exact_checks;
        println!(
            "{} exact values: {} of {} outside their {:.0} % intervals, {} allowed; {} of {} certain values wrong",
            if checks.passed { "✓" } else { "✗" },
            checks.outside,
            checks.checked,
            checks.level * 100.0,
            checks.allowed,
            checks.certain_wrong,
            checks.certain,
        );
        let below = &results.about.coverage.items_below;
        if !below.is_empty() {
            println!(
                "partial: {} items are below the status asked for",
                below.len()
            );
        }
        let rate = experiment.games as f64 / playing;
        println!(
            "{} games played in {playing:.2} s on {threads} threads: {rate:.0} games a second",
            experiment.games
        );
        println!("playing and estimating took {seconds:.2} s");
        println!(
            "{} estimates written to {}",
            results.rows.len(),
            out.display()
        );
        println!("run {id}");
        if let Some(forge_log) = forge_log {
            let tally = forge::tally(&forge_log)?;
            let won = |subject: &str| {
                let row = results
                    .rows
                    .iter()
                    .find(|row| row.statistic == "won" && row.subject == subject);
                row.and_then(|row| row.successes).unwrap_or(0)
            };
            let compared = forge::compare(
                (won("list"), experiment.games),
                (tally.won[0], tally.games()),
            )?;
            println!(
                "the list's deck won {} of {} games here and {} of {} in Forge, {} drawn; the difference's 95 % interval is {:.3} to {:.3}",
                won("list"),
                experiment.games,
                tally.won[0],
                tally.games(),
                tally.drawn,
                compared.low,
                compared.high
            );
            println!(
                "{}",
                if compared.finding {
                    "✗ a finding: chance does not explain the difference; trace it to a card or a rule"
                } else {
                    "✓ no finding: chance explains the difference"
                }
            );
            return Ok(!compared.finding);
        }
        Ok(checks.passed)
    };
    match go() {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::from(1),
        Err(problem) => {
            eprintln!("{problem}");
            std::process::ExitCode::from(2)
        }
    }
}

/// A WebAssembly build has no files to read; the library is its interface.
#[cfg(target_arch = "wasm32")]
fn main() {}
