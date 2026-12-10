//! `riffle-experiment`: run an experiment file and write its run folder; and, for a matchup,
//! write the decks Forge reads, or compare its games with Forge's and keep the comparison
//! in the run's record.

#[cfg(not(target_arch = "wasm32"))]
mod command {
    use std::path::{Path, PathBuf};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    use riffle_engine_runner::definition::{Kind, Matchup};
    use riffle_engine_runner::files::{Made, read, write};
    use riffle_engine_runner::record::Input;
    use riffle_engine_runner::statistics::LEVEL;
    use riffle_engine_runner::{Experiment, Inputs, Results, forge, play};

    const USAGE: &str = "usage: riffle-experiment run <experiment.json> --out <folder> [--threads <number>]
       riffle-experiment forge-decks <matchup.json> --out <folder>
       riffle-experiment forge <matchup.json> --log <forge.log> --forge-version <version> --out <folder> [--threads <number>]";

    /// What the command line asks for.
    pub struct Args {
        command: String,
        definition: PathBuf,
        out: PathBuf,
        threads: usize,
        log: Option<PathBuf>,
        forge_version: Option<String>,
    }

    impl Args {
        /// Read the command line's arguments, the program's name left out.
        pub fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Self, String> {
            let usage = || USAGE.to_owned();
            let command = arguments.next().unwrap_or_default();
            if !matches!(command.as_str(), "run" | "forge-decks" | "forge") {
                return Err(usage());
            }
            let (mut definition, mut out, mut threads, mut log, mut forge_version) =
                (None, None, None, None, None);
            while let Some(argument) = arguments.next() {
                match argument.as_str() {
                    "--out" => out = arguments.next().map(PathBuf::from),
                    "--log" => log = arguments.next().map(PathBuf::from),
                    "--forge-version" => forge_version = arguments.next(),
                    "--threads" => {
                        let number = arguments.next().and_then(|number| number.parse().ok());
                        threads = Some(number.ok_or_else(usage)?);
                    }
                    _ if definition.is_none() => definition = Some(PathBuf::from(argument)),
                    _ => return Err(usage()),
                }
            }
            let forge = command == "forge";
            let (Some(definition), Some(out)) = (definition, out) else {
                return Err(usage());
            };
            if forge != (log.is_some() && forge_version.is_some()) {
                return Err(usage());
            }
            let available = std::thread::available_parallelism().map_or(1, usize::from);
            Ok(Self {
                command,
                definition,
                out,
                threads: threads.unwrap_or(available).max(1),
                log,
                forge_version,
            })
        }
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }

    fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
        move |error| format!("{}: {error}", path.display())
    }

    /// Run what the arguments ask for, and say whether every check passed.
    pub fn go(args: &Args) -> Result<bool, String> {
        let (experiment, inputs) = read(&args.definition)?;
        let matchup = match &experiment.run {
            Kind::Matchup(matchup) => Some(matchup),
            _ => None,
        };
        match (args.command.as_str(), matchup) {
            ("run", _) => run(args, &experiment, &inputs),
            ("forge-decks", Some(matchup)) => forge_decks(args, &experiment, &inputs, matchup),
            // Forge's log is read as the games of two decks.
            ("forge", Some(matchup)) if matchup.opponent.lists().len() == 1 => {
                compare(args, &experiment, &inputs)
            }
            ("forge", Some(_)) => Err("forge compares a matchup of two decks".to_owned()),
            (command, _) => Err(format!(
                "{command} takes a matchup, and {} is not one",
                args.definition.display()
            )),
        }
    }

    /// Run the experiment and write its folder, as `forge` may have added to it.
    fn played(
        args: &Args,
        experiment: &Experiment,
        inputs: &Inputs,
        add: impl FnOnce(&mut Results) -> Result<(), String>,
    ) -> Result<Results, String> {
        let (started, clock) = (now(), Instant::now());
        let played =
            play(experiment, inputs, args.threads).map_err(|problem| problem.to_string())?;
        let playing = clock.elapsed().as_secs_f64();
        let mut results = (played.estimate(args.threads)).map_err(|problem| problem.to_string())?;
        let seconds = clock.elapsed().as_secs_f64();
        add(&mut results)?;
        let made = Made {
            started,
            ended: now(),
            threads: args.threads,
        };
        let id = write(&results, &args.out, &made)?;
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
        let (games, threads) = (experiment.games, args.threads);
        let rate = games as f64 / playing;
        println!(
            "{games} games played in {playing:.2} s on {threads} threads: {rate:.0} games a second"
        );
        println!("playing and estimating took {seconds:.2} s");
        let out = args.out.display();
        println!("{} estimates written to {out}", results.rows.len());
        println!("run {id}");
        Ok(results)
    }

    fn run(args: &Args, experiment: &Experiment, inputs: &Inputs) -> Result<bool, String> {
        let results = played(args, experiment, inputs, |_| Ok(()))?;
        Ok(results.about.exact_checks.passed)
    }

    /// Write each seat's list as a Forge deck file.
    fn forge_decks(
        args: &Args,
        experiment: &Experiment,
        inputs: &Inputs,
        matchup: &Matchup,
    ) -> Result<bool, String> {
        let opponents = matchup.opponent.lists().iter().zip(&inputs.opponents);
        let lists = std::iter::once((&experiment.list, &inputs.list)).chain(opponents);
        std::fs::create_dir_all(&args.out).map_err(at(&args.out))?;
        for (seat, (path, list)) in (1..).zip(lists) {
            let stem = Path::new(path).file_stem();
            let stem = stem.map_or_else(
                || format!("seat-{seat}"),
                |stem| stem.to_string_lossy().into_owned(),
            );
            let file = args.out.join(format!("{seat}-{stem}.dck"));
            let deck = forge::deck(&experiment.game, &stem, list);
            std::fs::write(&file, deck).map_err(at(&file))?;
            println!("wrote {}", file.display());
        }
        Ok(true)
    }

    /// Run the matchup, compare it with Forge's log, and keep the comparison in the record.
    fn compare(args: &Args, experiment: &Experiment, inputs: &Inputs) -> Result<bool, String> {
        let (Some(log), Some(version)) = (&args.log, &args.forge_version) else {
            return Err(USAGE.to_owned());
        };
        let text = std::fs::read_to_string(log).map_err(at(log))?;
        let mut won = 0;
        let results = played(args, experiment, inputs, |results| {
            won = (results.rows.iter())
                .find(|row| row.statistic == "won" && row.subject == "list")
                .and_then(|row| row.successes)
                .unwrap_or(0);
            let compared = forge::compared((won, experiment.games), &text, version)?;
            results.inputs.push(Input {
                name: "forge log".to_owned(),
                version: version.clone(),
                sha256: compared.log_sha256.clone(),
                kind: "File",
            });
            results.about.forge = Some(compared);
            Ok(())
        })?;
        let Some(compared) = &results.about.forge else {
            return Err("the comparison was not kept".to_owned());
        };
        let (forge, kept) = (&compared.forge_games, &compared.comparison);
        println!(
            "the list's deck won {} of {} games here and {} of {} in Forge {version}, {} drawn; the difference's {:.0} % interval is {:.3} to {:.3}",
            won,
            experiment.games,
            forge.won[0],
            forge.games(),
            forge.drawn,
            LEVEL * 100.0,
            kept.low,
            kept.high
        );
        println!(
            "{}",
            if kept.finding {
                "✗ a finding: chance does not explain the difference; trace it to a card or a rule"
            } else {
                "✓ no finding: chance explains the difference"
            }
        );
        Ok(!kept.finding)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let done = command::Args::parse(std::env::args().skip(1)).and_then(|args| command::go(&args));
    match done {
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
