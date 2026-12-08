//! Matchups compared with Forge, the open-source Magic program, as a second opinion on the
//! rules: the same two decks are played many times by Forge's computer players and by the
//! engine's, and a difference in the share of games each deck wins that chance does not
//! explain is a finding, to be traced to a card or a rule.
//!
//! Forge runs as a program of its own, from the command line, in its simulation mode
//! (`forge.sh sim -d <deck> <deck> -n <games>`). Nothing of it is linked here: this module
//! writes the deck files it reads and reads the result lines it prints. Each game's line
//! names the winner as `Ai(1)` or `Ai(2)`, the seats of the decks in the order given, and a
//! drawn game's line says it ended in a draw. That form is Forge's own and may change with
//! its version; a log with no result line in it is refused rather than read as no games.
//!
//! A comparison is kept in the run's record: Forge's version, its log by digest, the games
//! each seat won there, and the interval of the difference with its verdict.

use serde::Serialize;

use crate::record::sha256;
use crate::statistics::{Estimate, LEVEL, wilson};

/// A list's main section as a Forge deck file.
pub fn deck(game: &str, name: &str, list: &str) -> String {
    let read = riffle_core_lists::parse(game, list);
    let main = read
        .entries
        .iter()
        .filter(|entry| crate::list::main(&entry.section));
    let lines: Vec<String> = main
        .map(|entry| format!("{} {}", entry.count, entry.name))
        .collect();
    format!("[metadata]\nName={name}\n[Main]\n{}\n", lines.join("\n"))
}

/// The games of a Forge log: those each seat won, and those drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub won: [u64; 2],
    pub drawn: u64,
}

impl Tally {
    pub fn games(&self) -> u64 {
        self.won[0] + self.won[1] + self.drawn
    }
}

/// Count the result lines of a Forge simulation's output.
pub fn tally(log: &str) -> Result<Tally, String> {
    let mut tally = Tally::default();
    for line in log
        .lines()
        .filter(|line| line.contains("Game ") && line.contains(" ended"))
    {
        if line.contains("Draw") {
            tally.drawn += 1;
        } else if let Some(seat) = line
            .split("Ai(")
            .nth(1)
            .and_then(|rest| rest.chars().next())
        {
            match seat {
                '1' => tally.won[0] += 1,
                '2' => tally.won[1] += 1,
                _ => return Err(format!("a result line names a third seat: {line}")),
            }
        }
    }
    if tally.games() == 0 {
        return Err("the log has no game's result in it".to_owned());
    }
    Ok(tally)
}

/// The share of games the list's deck won in each program, and the interval of their
/// difference.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub riffle: Estimate,
    pub forge: Estimate,
    /// The level of the interval of the difference.
    pub level: f64,
    /// The interval of the engine's share less Forge's.
    pub low: f64,
    pub high: f64,
    /// Whether the interval holds no difference at all, so that chance does not explain it.
    pub finding: bool,
}

/// Compare the share of games won by the list's deck in the engine's games and in Forge's.
///
/// The interval of the difference is Newcombe's hybrid score interval, built from each
/// share's Wilson interval ("Interval estimation for the difference between independent
/// proportions", Statistics in Medicine 17, 1998, method 10), which keeps its coverage for
/// shares near 0 or 1 where the textbook interval does not.
pub fn compare(riffle: (u64, u64), forge: (u64, u64)) -> Result<Comparison, String> {
    let (ours, theirs) = (wilson(riffle.0, riffle.1), wilson(forge.0, forge.1));
    let parts = |estimate: &Estimate| {
        Some((
            estimate.value?,
            estimate.interval_low?,
            estimate.interval_high?,
        ))
    };
    let (Some((p1, l1, u1)), Some((p2, l2, u2))) = (parts(&ours), parts(&theirs)) else {
        return Err(format!(
            "{riffle:?} and {forge:?} are not both shares of some games"
        ));
    };
    let low = p1 - p2 - ((p1 - l1).powi(2) + (u2 - p2).powi(2)).sqrt();
    let high = p1 - p2 + ((u1 - p1).powi(2) + (p2 - l2).powi(2)).sqrt();
    Ok(Comparison {
        riffle: ours,
        forge: theirs,
        level: LEVEL,
        low,
        high,
        finding: low > 0.0 || high < 0.0,
    })
}

/// A matchup's games compared with Forge's, as the run's record keeps it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Compared {
    /// Forge's version, as the person who ran it gives it: its log does not say.
    pub forge_version: String,
    /// The SHA-256 of Forge's log, which the record names among what the run read.
    pub log_sha256: String,
    /// The games of Forge's log, by the seat that won them.
    pub forge_games: Tally,
    pub comparison: Comparison,
}

/// Compare the games the list's deck won here, out of all played, with a Forge log of the
/// same matchup.
pub fn compared(won: (u64, u64), log: &str, forge_version: &str) -> Result<Compared, String> {
    let forge_games = tally(log)?;
    Ok(Compared {
        forge_version: forge_version.to_owned(),
        log_sha256: sha256(log.as_bytes()),
        comparison: compare(won, (forge_games.won[0], forge_games.games()))?,
        forge_games,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
Simulation mode
Game Result: Game 1 ended in 4572 ms. Ai(1)-red-green has won!
Game Result: Game 2 ended in a Draw! Took 9120 ms.
Game Result: Game 3 ended in 3311 ms. Ai(2)-mono-red has won!
Game Result: Game 4 ended in 2990 ms. Ai(1)-red-green has won!
";

    #[test]
    fn a_forge_log_is_counted_by_seat_and_a_log_without_results_is_refused() {
        let tally = tally(LOG).expect("the log reads");
        assert_eq!(
            tally,
            Tally {
                won: [2, 1],
                drawn: 1
            }
        );
        assert!(super::tally("Simulation mode\n").is_err());
    }

    #[test]
    fn a_deck_file_holds_the_main_section_in_forge_s_form() {
        let written = deck(
            "mtg",
            "red-green",
            "4 Lightning Bolt\n20 Mountain\n\nSideboard\n2 Shock\n",
        );
        assert_eq!(
            written,
            "[metadata]\nName=red-green\n[Main]\n4 Lightning Bolt\n20 Mountain\n"
        );
    }

    #[test]
    fn a_difference_chance_explains_is_no_finding_and_one_it_does_not_is() {
        // Newcombe's worked example 1 for method 10: 56/70 against 48/80, interval
        // 0.0524 to 0.3339.
        let worked = compare((56, 70), (48, 80)).unwrap();
        assert!((worked.low - 0.0524).abs() < 1e-4 && (worked.high - 0.3339).abs() < 1e-4);
        assert!(worked.finding);
        assert!(!compare((50, 100), (55, 100)).unwrap().finding);
        assert!(compare((0, 0), (5, 10)).is_err());
    }

    #[test]
    fn a_comparison_names_forge_s_version_and_its_log_by_digest() {
        let kept = compared((30, 40), LOG, "2.0.03").unwrap();
        assert_eq!(kept.forge_version, "2.0.03");
        assert_eq!(kept.log_sha256, sha256(LOG.as_bytes()));
        assert_eq!(kept.forge_games.games(), 4);
        assert_eq!(kept.comparison, compare((30, 40), (2, 4)).unwrap());
        assert!(compared((30, 40), "", "2.0.03").is_err());
    }
}
