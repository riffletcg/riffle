//! Matchups: two decks played against each other under the full rules, each seat by a
//! stated policy.
//!
//! The run reports the share of games each deck won, the share drawn or unfinished at the
//! last turn, and the mean number of turns a game lasted. The list's deck goes first in the
//! even-numbered games and second in the others, so neither deck has the first turn more
//! often. No number of a matchup has a closed form, and none is checked.

use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::policy::{Search, Uniform};
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Chooser, PlayerId, Rules, Seats};

use riffle_engine::Problem;
use serde_json::json;

use crate::definition::{Matchup, Player};
use crate::results::Row;
use crate::statistics::bootstrap_mean;
use crate::tally::count;

pub(crate) struct Plan<'a> {
    rules: &'static Rules,
    matchup: &'a Matchup,
    /// The list's deck, then the opponent's.
    decks: [Vec<Arc<Behaviour>>; 2],
}

// The counters: the games each deck won, the games drawn or unfinished, then the games by
// the turns they lasted.
const WON: usize = 0;
const DRAWN: usize = 2;
const LASTED: usize = 3;

impl<'a> Plan<'a> {
    pub fn new(
        rules: &'static Rules,
        matchup: &'a Matchup,
        decks: [Vec<Arc<Behaviour>>; 2],
    ) -> Result<Self, Problem> {
        for player in &matchup.policies {
            seat(player, 0, 0, 1)?;
        }
        Ok(Self {
            rules,
            matchup,
            decks,
        })
    }

    /// Play the games and return the counters.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        let turns = self.matchup.turns;
        let player = || {
            move |index: u64, counters: &mut [u64]| {
                // The deck in seat 0 goes first, so the decks change seats every other game.
                let swapped = index % 2 == 1;
                let deck = |seat: usize| usize::from(swapped) ^ seat;
                let decks = [self.decks[deck(0)].clone(), self.decks[deck(1)].clone()];
                let mut policies = Stream::new(seed, Use::Policies, 1 << 62 | index);
                let policy_seed = u64::from(policies.word()) << 32 | u64::from(policies.word());
                let mut choosers: Vec<Box<dyn Chooser>> = (0..2)
                    .map(|at| {
                        let named = &self.matchup.policies[deck(at)];
                        seat(named, policy_seed, at, turns).expect("the policies were checked")
                    })
                    .collect();
                let [first, second] = &mut choosers[..] else {
                    unreachable!("a matchup has two seats")
                };
                let mut seats = Seats(vec![first.as_mut(), second.as_mut()]);
                let mut game = (self.rules.deal)(&decks, Stream::new(seed, Use::Games, index));
                (self.rules.start)(&mut game, &mut seats);
                (self.rules.play)(&mut game, &mut seats, turns);
                match game.winner() {
                    Some(winner) => counters[WON + deck(winner)] += 1,
                    None => counters[DRAWN] += 1,
                }
                counters[LASTED + game.turn.min(turns) as usize] += 1;
            }
        };
        count(games, threads, LASTED + turns as usize + 1, player)
    }

    /// The estimates the counters give.
    pub fn rows(
        &self,
        counters: &[u64],
        games: u64,
        seed: u64,
        threads: usize,
    ) -> Result<Vec<Row>, Problem> {
        let lasted = bootstrap_mean(&counters[LASTED..], seed, 0, threads);
        Ok(vec![
            Row::share("won", "list", counters[WON], games),
            Row::share("won", "opponent", counters[WON + 1], games),
            Row::share("drawn", "either", counters[DRAWN], games),
            Row::new("mean_turns", "either", lasted),
        ])
    }
}

/// The chooser a seat's policy names.
fn seat(player: &Player, seed: u64, at: PlayerId, turns: u32) -> Result<Box<dyn Chooser>, Problem> {
    match (
        player.name.as_str(),
        player.version.as_str(),
        player.playouts,
    ) {
        (Uniform::NAME, Uniform::VERSION, None) => Ok(Box::new(Uniform::new(seed, at))),
        (Search::NAME, Search::VERSION, Some(playouts)) if playouts > 0 => {
            Ok(Box::new(Search::new(seed, at, playouts, turns)))
        }
        _ => {
            let params = [
                ("name", json!(player.name)),
                ("version", json!(player.version)),
                (
                    "policies",
                    json!([
                        {"name": Uniform::NAME, "version": Uniform::VERSION},
                        {"name": Search::NAME, "version": Search::VERSION, "playouts": true},
                    ]),
                ),
            ];
            Err(Problem::new("run.policy_unknown", &params))
        }
    }
}
