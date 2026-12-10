//! Each player's chance of making an event's cut, found by playing out its remaining rounds.
//!
//! The tables given hold the rounds played and the round in progress: a table of two players
//! whose result is not recorded is a match of the round in progress. Each later round is
//! paired by the crate's own rule, ranked as the standings rank players, a random
//! tiebreaker's numbers drawn from the projection's seed. A match won is recorded as two
//! games to none, a match drawn as no games, as a draw agreed by both players is. Every match is decided by the same chances of a
//! win, a draw, and a loss for its first player, who is the higher ranked in a round the
//! crate paired. A player who has left the event, and so is not among the players given,
//! is paired no more but still counts as an opponent.
//!
//! After the last round the players are ranked by points, then by each tiebreaker in turn,
//! each read to nine decimal places, but for a random one, which is not read. Players still
//! equal share the places left in the cut between them evenly, which is what a random
//! draw for those places gives on average.
//!
//! **Method.** When at most [`EXACT`] matches are left, every one of their 3^[`EXACT`] or
//! fewer outcomes is counted with its chance, and the chances are exact. Otherwise the event
//! is played out `runs` times, each run's matches decided by a SplitMix64 stream drawn from
//! the seed and the run's number, and each chance is the mean over the runs with its
//! standard error. Both use only IEEE 754 arithmetic in a fixed order, so a seed gives the
//! same answer on every host.
//!
//! The asked player's chances after each result of this round are found the same way with
//! that match's result fixed: by counting, or by the same runs with only that result
//! changed. This round is the round in progress, or, when none is, the next round as the
//! crate pairs it.

use std::cmp::Ordering;

use riffle_core_api::{
    Code, CutChance, CutMethod, CutOdds, IfPlayed, MatchRates, PlayedTable, PlayerCut, Problem,
    Projection, Scoring, Stamp, Value, saturate,
};

use crate::scoring::{self, number};
use crate::tally::{Entrants, Side, Tally, order};
use crate::{mix, pair};

/// The most matches whose outcomes are all counted: 3^10, or 59,049, outcomes.
pub const EXACT: u32 = 10;
/// The most runs a projection plays out.
pub const RUNS: u32 = 100_000;
/// The fewest runs that give an estimate a standard error.
const FEWEST_RUNS: u32 = 2;
/// How far the chances of a win, a draw, and a loss may add up from 1.
const SLACK: f64 = 1e-9;

/// Each player's chance of making the cut, and the asked player's after each result of
/// this round; the module's notes give the method.
pub fn cut_odds(players: &[String], tables: &[PlayedTable], projection: &Projection) -> CutOdds {
    let event = Event::new(players, tables, projection);
    let exact = event.matches() <= EXACT as usize;
    let problems = problems(projection, exact);
    let (players, this_round) = if !problems.is_empty() {
        (Vec::new(), None)
    } else if exact {
        event.counted()
    } else {
        event.estimated()
    };
    CutOdds {
        stamp: Stamp::default(),
        method: if exact {
            CutMethod::Exact
        } else {
            CutMethod::MonteCarlo
        },
        players,
        this_round,
        problems,
    }
}

/// What is wrong with a projection's numbers.
fn problems(projection: &Projection, exact: bool) -> Vec<Problem> {
    let mut problems = Vec::new();
    if let Some(rates) = &projection.rates {
        let shares = [rates.win, rates.draw, rates.loss];
        let total: f64 = shares.iter().sum();
        if !shares.iter().all(|share| (0.0..=1.0).contains(share)) || (total - 1.0).abs() > SLACK {
            let params = [
                ("win", number(rates.win)),
                ("draw", number(rates.draw)),
                ("loss", number(rates.loss)),
            ];
            let code = Code::PairingsRatesInvalid;
            problems.push(Problem::new(code, "/projection/rates", &params));
        }
    }
    problems.extend(scoring::problems(
        &projection.scoring,
        "/projection/scoring",
    ));
    if !exact && projection.runs < FEWEST_RUNS {
        let params = [("minimum", Value::from(FEWEST_RUNS))];
        let code = Code::PairingsRunsNeeded;
        problems.push(Problem::new(code, "/projection/runs", &params));
    }
    if !exact && projection.runs > RUNS {
        let params = [
            ("name", Value::from("runs")),
            ("value", Value::from(projection.runs)),
            ("maximum", Value::from(RUNS)),
        ];
        problems.push(Problem::new(
            Code::MathTooLarge,
            "/projection/runs",
            &params,
        ));
    }
    problems
}

/// The result of a match for one of its players.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    Win,
    Draw,
    Loss,
}

impl Outcome {
    const ALL: [Self; 3] = [Self::Win, Self::Draw, Self::Loss];

    /// The same result for the other player.
    fn flipped(self) -> Self {
        match self {
            Self::Win => Self::Loss,
            Self::Draw => Self::Draw,
            Self::Loss => Self::Win,
        }
    }

    /// The result's place in [`Outcome::ALL`].
    fn index(self) -> usize {
        match self {
            Self::Win => 0,
            Self::Draw => 1,
            Self::Loss => 2,
        }
    }
}

/// A table of a round by its players' numbers: a match, or one player with a bye.
type Table = (usize, Option<usize>);

/// Play a table with a result for its first player: a match won two games to none, drawn
/// with no games, or lost none to two, or a bye.
fn play(tally: &mut Tally, table: Table, outcome: Outcome, scoring: &Scoring) {
    let side = |opponent, outcome| {
        let (outcome, games) = match outcome {
            Outcome::Win => (Ordering::Greater, (2, 0, 0)),
            Outcome::Draw => (Ordering::Equal, (0, 0, 0)),
            Outcome::Loss => (Ordering::Less, (0, 2, 0)),
        };
        Side {
            opponent,
            outcome,
            bye: false,
            games,
        }
    };
    match table {
        (player, None) => {
            let bye = Side {
                opponent: None,
                outcome: Ordering::Greater,
                bye: true,
                games: (0, 0, 0),
            };
            tally.count(player, &bye, scoring);
        }
        (first, Some(second)) => {
            tally.count(first, &side(Some(second), outcome), scoring);
            tally.count(second, &side(Some(first), outcome.flipped()), scoring);
        }
    }
}

/// The asked player's match this round.
#[derive(Clone, Copy)]
struct Asked {
    player: usize,
    opponent: usize,
    /// The match's place among this round's matches.
    number: usize,
    /// Whether the player is first at the table.
    first: bool,
}

impl Asked {
    /// A result for the asked player as the result for the table's first player.
    fn for_first(self, outcome: Outcome) -> Outcome {
        if self.first {
            outcome
        } else {
            outcome.flipped()
        }
    }
}

/// An event as a projection plays it out.
struct Event<'a> {
    /// The ids of the players given, each once, in order: player `n` is entrant `n`.
    players: Vec<String>,
    scoring: &'a Scoring,
    cut: usize,
    /// The chances of a win, a draw, and a loss.
    rates: [f64; 3],
    /// Where the event stands before this round.
    start: Tally,
    round: Vec<Table>,
    /// The rounds after this one.
    later: u32,
    asked: Option<Asked>,
    runs: u32,
    seed: u32,
}

impl<'a> Event<'a> {
    fn new(players: &[String], tables: &[PlayedTable], projection: &'a Projection) -> Self {
        let scoring = &projection.scoring;
        let entrants = Entrants::new(players, tables);
        let in_progress = |table: &&PlayedTable| {
            table.first.is_some()
                && table.second.is_some()
                && (table.first_wins.is_none() || table.second_wins.is_none())
        };
        let (playing, done): (Vec<&PlayedTable>, Vec<&PlayedTable>) =
            tables.iter().partition(in_progress);
        let done: Vec<PlayedTable> = done.into_iter().cloned().collect();
        let start = entrants.tally(&done, scoring);
        let Entrants { players, numbers } = entrants;
        let mut event = Self {
            players,
            scoring,
            cut: projection.cut as usize,
            rates: projection
                .rates
                .as_ref()
                .map_or([0.5, 0.0, 0.5], |MatchRates { win, draw, loss }| {
                    [*win, *draw, *loss]
                }),
            start,
            round: Vec::new(),
            later: projection.rounds.saturating_sub(1),
            asked: None,
            runs: projection.runs,
            seed: projection.seed,
        };
        let number = |player: &Option<String>| numbers[player.as_deref().unwrap_or_default()];
        event.round = if !playing.is_empty() {
            let table = |table: &&PlayedTable| (number(&table.first), Some(number(&table.second)));
            playing.iter().map(table).collect()
        } else if projection.rounds > 0 {
            event.next_round(&event.start)
        } else {
            Vec::new()
        };
        let asked = projection
            .player
            .as_deref()
            .and_then(|player| numbers.get(player));
        event.asked = asked
            .filter(|player| **player < event.players.len())
            .and_then(|player| event.match_of(*player));
        event
    }

    /// The player's match in this round, if they have one.
    fn match_of(&self, player: usize) -> Option<Asked> {
        let matches = self
            .round
            .iter()
            .filter_map(|(first, second)| Some((*first, (*second)?)));
        matches.enumerate().find_map(|(number, (first, second))| {
            let opponent = match player {
                _ if player == first => second,
                _ if player == second => first,
                _ => return None,
            };
            Some(Asked {
                player,
                opponent,
                number,
                first: player == first,
            })
        })
    }

    /// How many matches are left to play: this round's, then every later round's.
    fn matches(&self) -> usize {
        let each = self.players.len() / 2;
        matches_in(&self.round).saturating_add(each.saturating_mul(self.later as usize))
    }

    fn rate(&self, outcome: Outcome) -> f64 {
        self.rates[outcome.index()]
    }

    /// The next round as the crate pairs it, ranked as the standings rank players.
    fn next_round(&self, tally: &Tally) -> Vec<Table> {
        let order = order(&self.keys(tally, true));
        let had_bye = |player: usize| tally.byes[player];
        let met = |one: usize, other: usize| tally.opponents[one].contains(&other);
        let (bye, pairs) = pair(&order, &had_bye, &met);
        let matches = pairs
            .into_iter()
            .map(|(first, second)| (first, Some(second)));
        matches.chain(bye.map(|player| (player, None))).collect()
    }

    /// A round played with the results given to its matches, in order.
    fn play(&self, tally: &mut Tally, round: &[Table], outcomes: &[Outcome]) {
        let mut outcomes = outcomes.iter();
        for table in round {
            let outcome = match table.1 {
                Some(_) => outcomes.next().copied().unwrap_or(Outcome::Draw),
                None => Outcome::Win,
            };
            play(tally, *table, outcome, self.scoring);
        }
    }

    /// The chances found by counting every outcome.
    fn counted(&self) -> (Vec<PlayerCut>, Option<IfPlayed>) {
        let mut chances = vec![0.0; self.players.len()];
        let mut after = [0.0; 3];
        for outcomes in every_outcome(matches_in(&self.round)) {
            // The chance of this round's results but the asked match's.
            let rest: f64 = outcomes
                .iter()
                .enumerate()
                .filter(|(number, _)| self.asked.is_none_or(|asked| asked.number != *number))
                .map(|(_, outcome)| self.rate(*outcome))
                .product();
            if rest > 0.0 {
                let mut tally = self.start.clone();
                self.play(&mut tally, &self.round, &outcomes);
                let shares = self.expected(&tally, self.later);
                let asked = self.asked.map(|asked| (asked, outcomes[asked.number]));
                let weight = rest * asked.map_or(1.0, |(_, outcome)| self.rate(outcome));
                for (chance, share) in chances.iter_mut().zip(&shares) {
                    *chance += weight * share;
                }
                if let Some((asked, outcome)) = asked {
                    after[asked.for_first(outcome).index()] += rest * shares[asked.player];
                }
            }
        }
        let exact = |chance| CutChance {
            chance,
            error: None,
        };
        let chances = chances.into_iter().map(exact).collect();
        (self.in_order(chances), self.if_played(after.map(exact)))
    }

    /// Each player's expected share of the cut over every outcome of the rounds left.
    fn expected(&self, tally: &Tally, left: u32) -> Vec<f64> {
        if left == 0 {
            return self.shares(tally);
        }
        let round = self.next_round(tally);
        let mut expected = vec![0.0; self.players.len()];
        for outcomes in every_outcome(matches_in(&round)) {
            let weight: f64 = outcomes.iter().map(|outcome| self.rate(*outcome)).product();
            if weight > 0.0 {
                let mut next = tally.clone();
                self.play(&mut next, &round, &outcomes);
                let shares = self.expected(&next, left - 1);
                for (sum, share) in expected.iter_mut().zip(shares) {
                    *sum += weight * share;
                }
            }
        }
        expected
    }

    /// The chances found by playing the event out at random, run by run.
    fn estimated(&self) -> (Vec<PlayerCut>, Option<IfPlayed>) {
        let mut chances = vec![Mean::default(); self.players.len()];
        let mut after = [Mean::default(); 3];
        for run in 0..self.runs {
            for (mean, share) in chances.iter_mut().zip(self.run(run, None)) {
                mean.add(share);
            }
            if let Some(asked) = self.asked {
                for outcome in Outcome::ALL {
                    let shares = self.run(run, Some(asked.for_first(outcome)));
                    after[outcome.index()].add(shares[asked.player]);
                }
            }
        }
        let chances = chances.into_iter().map(Mean::chance).collect();
        (
            self.in_order(chances),
            self.if_played(after.map(Mean::chance)),
        )
    }

    /// Each player's share of the cut after one run, with the asked match's result fixed
    /// when one is given. A fixed result still draws its number, so that the rest of the run
    /// is the same.
    fn run(&self, run: u32, fixed: Option<Outcome>) -> Vec<f64> {
        let mut random = Random::new(self.seed, run);
        let mut tally = self.start.clone();
        let mut round = self.round.clone();
        for left in (0..=self.later).rev() {
            let mut outcomes: Vec<Outcome> = (0..matches_in(&round))
                .map(|_| random.outcome(self.rates))
                .collect();
            if let (Some(fixed), Some(asked), true) = (fixed, self.asked, left == self.later) {
                outcomes[asked.number] = fixed;
            }
            self.play(&mut tally, &round, &outcomes);
            if left > 0 {
                round = self.next_round(&tally);
            }
        }
        self.shares(&tally)
    }

    fn if_played(&self, after: [CutChance; 3]) -> Option<IfPlayed> {
        let [win, draw, loss] = after;
        self.asked.map(|asked| IfPlayed {
            player: self.players[asked.player].clone(),
            opponent: self.players[asked.opponent].clone(),
            win,
            draw,
            loss,
        })
    }

    /// The players' chances in the order of the standings before this round.
    fn in_order(&self, chances: Vec<CutChance>) -> Vec<PlayerCut> {
        let mut chances: Vec<Option<CutChance>> = chances.into_iter().map(Some).collect();
        order(&self.keys(&self.start, true))
            .into_iter()
            .filter_map(|player| {
                let cut = chances[player].take()?;
                Some(PlayerCut {
                    player: self.players[player].clone(),
                    cut,
                })
            })
            .collect()
    }

    /// Each player's share of the cut: one for a place in it, none for a place below it,
    /// and for players equal at its edge the places left in it, shared evenly.
    fn shares(&self, tally: &Tally) -> Vec<f64> {
        let keys = self.keys(tally, false);
        let order = order(&keys);
        let mut shares = vec![0.0; keys.len()];
        let mut above = 0;
        for equal in order.chunk_by(|one, other| keys[*one] == keys[*other]) {
            let left = self.cut.saturating_sub(above).min(equal.len());
            for player in equal {
                shares[*player] = left as f64 / equal.len() as f64;
            }
            above += equal.len();
        }
        shares
    }

    /// Each player's place as a key that sorts greater for a better place; a random
    /// tiebreaker draws from the projection's seed when asked to, and reads nothing when not.
    fn keys(&self, tally: &Tally, random: bool) -> Vec<Vec<i64>> {
        let seed = random.then_some((self.seed, self.players.as_slice()));
        tally.keys(self.scoring, self.players.len(), seed)
    }
}

/// How many matches, not byes, a round holds.
fn matches_in(round: &[Table]) -> usize {
    round.iter().filter(|table| table.1.is_some()).count()
}

/// Every way a number of matches can end, the first match's result changing slowest.
fn every_outcome(matches: usize) -> impl Iterator<Item = Vec<Outcome>> {
    let count = 3_usize.pow(saturate(matches));
    (0..count).map(move |mut code| {
        let mut outcomes = vec![Outcome::Win; matches];
        for outcome in outcomes.iter_mut().rev() {
            *outcome = Outcome::ALL[code % 3];
            code /= 3;
        }
        outcomes
    })
}

/// A running mean and variance, by Welford's method.
#[derive(Clone, Copy, Default)]
struct Mean {
    count: u32,
    mean: f64,
    /// The sum of squared differences from the mean.
    squares: f64,
}

impl Mean {
    fn add(&mut self, value: f64) {
        self.count += 1;
        let change = value - self.mean;
        self.mean += change / f64::from(self.count);
        self.squares += change * (value - self.mean);
    }

    /// The mean, with the standard error of a sample's mean.
    fn chance(self) -> CutChance {
        let count = f64::from(self.count);
        let error = (self.count > 1).then(|| (self.squares / (count - 1.0) / count).sqrt());
        CutChance {
            chance: self.mean,
            error,
        }
    }
}

/// SplitMix64 (Steele, Lea, and Flood, 2014), one stream for each run of a seed.
struct Random(u64);

impl Random {
    const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

    fn new(seed: u32, run: u32) -> Self {
        Self(mix((u64::from(seed) << 32) | u64::from(run)))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(Self::GAMMA);
        mix(self.0)
    }

    /// A match's result for its first player, by the chances of a win, a draw, and a loss.
    fn outcome(&mut self, rates: [f64; 3]) -> Outcome {
        let share = (self.next() >> 11) as f64 / (1_u64 << 53) as f64;
        if share < rates[0] {
            Outcome::Win
        } else if share < rates[0] + rates[1] {
            Outcome::Draw
        } else {
            Outcome::Loss
        }
    }
}
