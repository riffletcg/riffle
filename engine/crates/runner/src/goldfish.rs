//! Goldfish games: the deck played out by one pilot against an opponent who does nothing.
//!
//! For each outcome asked about, the run reports the share of games in which it had
//! happened by each turn and the mean turn it first happened on, among the games where it
//! did. In Magic two of its numbers have a closed form and carry the core's exact value:
//! the share of hands kept by each look of the pilot's mulligan table, and, for a pilot who
//! keeps every hand, the share of games with a land played by each turn. Flesh and Blood
//! has no mulligan and no lands, and none of its numbers is checked.

use std::sync::Arc;

use riffle_core_api::Look;
use riffle_core_math::{cards_seen, draw, mulligans};
use riffle_engine::goldfish::goldfish;
use riffle_engine::language::Behaviour;
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Chooser, Rules};
use riffle_engine_fab::Strike;
use riffle_engine_mtg::{Curve, HAND_SIZE, Outcome, PILOT, Setup, first_turn};

use riffle_engine::Problem;

use crate::definition::Goldfish;
use crate::results::Row;
use crate::run::core_refused;
use crate::statistics::{REPLICATES, bootstrap_mean};
use crate::tally::count;

pub(crate) struct Plan<'a> {
    pub rules: &'static Rules,
    pub goldfish: &'a Goldfish,
    pub deck: Vec<Arc<Behaviour>>,
}

/// The pilots each game is played by, as a definition names them.
pub(crate) const PILOTS: [(&str, &str, &str); 2] = [
    (riffle_engine_mtg::GAME, Curve::NAME, Curve::VERSION),
    (riffle_engine_fab::GAME, Strike::NAME, Strike::VERSION),
];

/// A name for an outcome, as a row's subject.
pub fn label(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Damage(amount) => format!("damage>={amount}"),
        Outcome::Cast(name) => format!("cast:{name}"),
        Outcome::Lands(count) => format!("lands>={count}"),
    }
}

impl Plan<'_> {
    fn magic(&self) -> bool {
        self.rules.game == riffle_engine_mtg::GAME
    }

    fn pilot(&self) -> Box<dyn Chooser> {
        if self.magic() {
            Box::new(Curve {
                keep: self.goldfish.policy.keep.clone(),
            })
        } else {
            Box::new(Strike)
        }
    }

    fn lands(&self) -> u32 {
        self.deck
            .iter()
            .filter(|card| card.types.iter().any(|kind| kind == "land"))
            .count() as u32
    }

    // The counters: for each outcome, the games by the turn it first happened on, with
    // the games where it never did at 0; then the games by the mulligans taken.
    fn first(&self, outcome: usize, turn: u32) -> usize {
        outcome * (self.goldfish.turns as usize + 1) + turn as usize
    }

    fn kept(&self, mulligans: u32) -> usize {
        self.first(self.goldfish.outcomes.len(), 0) + mulligans as usize
    }

    /// The deck in copies that share nothing with it, one copy to each different card,
    /// for a thread to play with.
    fn own_deck(&self) -> Vec<Arc<Behaviour>> {
        let mut copies: Vec<(&Arc<Behaviour>, Arc<Behaviour>)> = Vec::new();
        let mut own = |card| match copies.iter().find(|(from, _)| Arc::ptr_eq(from, card)) {
            Some((_, copy)) => Arc::clone(copy),
            None => {
                copies.push((card, Arc::new(card.unshared())));
                Arc::clone(&copies[copies.len() - 1].1)
            }
        };
        self.deck.iter().map(&mut own).collect()
    }

    /// Play the games and return the counters.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        let setup = Setup {
            turns: self.goldfish.turns,
            on_the_play: self.goldfish.on_the_play,
        };
        let player = || {
            let (deck, mut pilot) = (self.own_deck(), self.pilot());
            move |index: u64, counters: &mut [u64]| {
                let game = goldfish(
                    self.rules,
                    &deck,
                    Stream::new(seed, Use::Games, index),
                    setup,
                    pilot.as_mut(),
                );
                for (number, outcome) in self.goldfish.outcomes.iter().enumerate() {
                    counters[self.first(number, first_turn(&game, outcome).unwrap_or(0))] += 1;
                }
                counters[self.kept(game.players[PILOT].mulligans)] += 1;
            }
        };
        count(games, threads, self.kept(HAND_SIZE as u32 + 1), player)
    }

    /// The pilot's mulligan table as the looks the core computes with: seven cards each
    /// time, and a last look that keeps anything.
    fn looks(&self) -> Vec<Look> {
        let look = |(keep_at_least, keep_at_most): (u32, u32)| Look {
            cards: HAND_SIZE as u32,
            keep_at_least,
            keep_at_most,
        };
        let table = self.goldfish.policy.keep.iter().copied();
        table.chain([(0, HAND_SIZE as u32)]).map(look).collect()
    }

    /// The estimates the counters give.
    pub fn rows(
        &self,
        counters: &[u64],
        games: u64,
        seed: u64,
        threads: usize,
    ) -> Result<Vec<Row>, Problem> {
        let (population, lands) = (self.deck.len() as u32, self.lands());
        let hand = (HAND_SIZE as u32).min(population);
        let keeps_all = self
            .goldfish
            .policy
            .keep
            .first()
            .is_none_or(|(fewest, most)| *fewest == 0 && *most >= hand);
        let mut rows = Vec::new();
        for (number, outcome) in self.goldfish.outcomes.iter().enumerate() {
            let subject = label(outcome);
            let mut by_now = 0;
            for turn in 1..=self.goldfish.turns {
                by_now += counters[self.first(number, turn)];
                // A pilot who keeps every hand has played a land by a turn exactly when
                // the cards seen by then hold one.
                let seen = cards_seen(hand, turn, self.goldfish.on_the_play).min(population);
                let exact = (self.magic() && keeps_all && *outcome == Outcome::Lands(1))
                    .then(|| draw(population, lands, seen, 1).at_least);
                let row = Row::share("outcome_by_turn", &subject, by_now, games).at(turn);
                rows.push(row.against(exact.flatten().as_ref()));
            }
            let mut happened =
                counters[self.first(number, 0)..=self.first(number, self.goldfish.turns)].to_vec();
            happened[0] = 0;
            let mean = bootstrap_mean(&happened, seed, number as u64 * REPLICATES, threads);
            rows.push(Row::new("outcome_mean_turn", &subject, mean));
        }
        if !self.magic() {
            return Ok(rows);
        }
        let table = mulligans(population, lands, &self.looks());
        if let Some(problem) = table.problems.first() {
            return Err(core_refused(&[problem.code.as_str()]));
        }
        let mut kept_by_now = 0;
        for (look, exact) in (0..).zip(&table.looks) {
            kept_by_now += counters[self.kept(look)];
            let row = Row::share("kept_by_look", "lands", kept_by_now, games).at(look + 1);
            rows.push(row.against(Some(&exact.kept_by_now)));
        }
        Ok(rows)
    }
}
