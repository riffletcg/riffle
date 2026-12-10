//! Goldfish games: the deck played out by one pilot against an opponent who does nothing.
//!
//! For each outcome asked about, the run reports the share of games in which it had
//! happened by each turn and the mean turn it first happened on, among the games where it
//! did. In a game whose hand is dealt and drawn as the core counts, such as Magic, two of
//! its numbers have a closed form and carry the core's exact value: the share of hands kept
//! by each look of the pilot's mulligan table, when the game has a mulligan, and, for a
//! pilot who keeps every hand, the share of games with a land played by each turn. Flesh and
//! Blood draws up to its hero's intellect and has no mulligan and no lands, and none of its
//! numbers is checked.

use std::sync::Arc;

use riffle_core_api::Look;
use riffle_core_math::{cards_seen, draw, mulligans};
use riffle_engine::goldfish::{Outcome, PILOT, Setup, first_turn, goldfish};
use riffle_engine::language::Behaviour;
use riffle_engine::policy::{self, Params, Policy, Seated};
use riffle_engine::rng::Stream;
use riffle_engine::{Hand, Played, Problem, saturate};
use serde_json::json;

use crate::definition::Goldfish;
use crate::results::Row;
use crate::run::core_refused;
use crate::statistics::{REPLICATES, bootstrap_mean};
use crate::tally::count;

pub(crate) struct Plan<'a> {
    pub played: Played,
    pub goldfish: &'a Goldfish,
    pub deck: Vec<Arc<Behaviour>>,
    /// The cards dealt into the pilot's sideboard.
    pub sideboard: Vec<Arc<Behaviour>>,
}

/// A name for an outcome, as a row's subject.
pub fn label(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Damage(amount) => format!("damage>={amount}"),
        Outcome::Cast(name) => format!("cast:{name}"),
        Outcome::Lands(count) => format!("lands>={count}"),
    }
}

impl Plan<'_> {
    /// The cards a hand is dealt, when the core counts the game's draws.
    fn dealt(&self) -> Option<u32> {
        match self.played.hand {
            Hand::Dealt(cards) => Some(cards),
            Hand::Intellect => None,
        }
    }

    /// The pilot's parameters: those the definition gives, and the pilot's defaults for
    /// the rest.
    fn params(&self) -> Params {
        let named = &self.goldfish.policy;
        let given = (named.keep.iter()).map(|keep| ("keep".to_owned(), json!(keep)));
        policy::find(&named.name, Some(&named.version), self.played.pilots)
            .expect("the pilot was checked")
            .completed(&given.collect())
    }

    /// The table the pilot keeps opening hands by, empty when it keeps every hand.
    fn keep(&self) -> Vec<(u32, u32)> {
        let keep = self.params().get("keep").cloned();
        keep.and_then(|keep| serde_json::from_value(keep).ok())
            .unwrap_or_default()
    }

    /// The pilot, as the definition names it, for a run's seed; a pilot keeps nothing
    /// between games.
    fn pilot(&self, seed: u64) -> Box<dyn Policy> {
        let named = &self.goldfish.policy;
        let seated = Seated {
            seed,
            seat: PILOT,
            turns: self.goldfish.turns,
        };
        let pilots = self.played.pilots;
        policy::build(
            &named.name,
            Some(&named.version),
            &self.params(),
            seated,
            pilots,
        )
        .expect("the pilot was checked")
    }

    fn lands(&self) -> u32 {
        let lands = (self.deck.iter()).filter(|card| card.types.iter().any(|kind| kind == "land"));
        saturate(lands.count())
    }

    // The counters: for each outcome, the games by the turn it first happened on, with
    // the games where it never did at 0; then the games by the mulligans taken.
    fn first(&self, outcome: usize, turn: u32) -> usize {
        outcome * (self.goldfish.turns as usize + 1) + turn as usize
    }

    fn kept(&self, mulligans: u32) -> usize {
        self.first(self.goldfish.outcomes.len(), 0) + mulligans as usize
    }

    /// The deck and the sideboard in copies that share nothing with them, one copy to each
    /// different card, for a thread to play with.
    fn own_cards(&self) -> [Vec<Arc<Behaviour>>; 2] {
        let mut copies: Vec<(&Arc<Behaviour>, Arc<Behaviour>)> = Vec::new();
        let mut own = |card| match copies.iter().find(|(from, _)| Arc::ptr_eq(from, card)) {
            Some((_, copy)) => Arc::clone(copy),
            None => {
                copies.push((card, Arc::new(card.unshared())));
                Arc::clone(&copies[copies.len() - 1].1)
            }
        };
        [&self.deck, &self.sideboard].map(|cards| cards.iter().map(&mut own).collect())
    }

    /// Play the games and return the counters.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        let setup = Setup {
            turns: self.goldfish.turns,
            on_the_play: self.goldfish.on_the_play,
        };
        let player = || {
            let ([deck, sideboard], mut pilot) = (self.own_cards(), self.pilot(seed));
            move |index: u64, counters: &mut [u64]| {
                let game = goldfish(
                    self.played.rules,
                    &deck,
                    &sideboard,
                    Stream::game(seed, index),
                    setup,
                    pilot.as_mut(),
                );
                for (number, outcome) in self.goldfish.outcomes.iter().enumerate() {
                    counters[self.first(number, first_turn(&game, outcome).unwrap_or(0))] += 1;
                }
                counters[self.kept(game.player(PILOT).mulligans)] += 1;
            }
        };
        let hand = self.dealt().unwrap_or_default();
        count(games, threads, self.kept(hand + 1), player)
    }

    /// The pilot's mulligan table as the looks the core computes with: a hand of the cards
    /// dealt each time, and a last look that keeps anything.
    fn looks(&self, hand: u32) -> Vec<Look> {
        let look = |(keep_at_least, keep_at_most): (u32, u32)| Look {
            cards: hand,
            keep_at_least,
            keep_at_most,
        };
        let table = self.keep().into_iter();
        table.chain([(0, hand)]).map(look).collect()
    }

    /// The estimates the counters give.
    pub fn rows(
        &self,
        counters: &[u64],
        games: u64,
        seed: u64,
        threads: usize,
    ) -> Result<Vec<Row>, Problem> {
        let (population, lands) = (saturate(self.deck.len()), self.lands());
        let dealt = self.dealt();
        let hand = dealt.unwrap_or_default().min(population);
        let keeps_all =
            (self.keep().first()).is_none_or(|(fewest, most)| *fewest == 0 && *most >= hand);
        let mut rows = Vec::new();
        for (number, outcome) in self.goldfish.outcomes.iter().enumerate() {
            let subject = label(outcome);
            let mut by_now = 0;
            for turn in 1..=self.goldfish.turns {
                by_now += counters[self.first(number, turn)];
                // A pilot who keeps every hand has played a land by a turn exactly when
                // the cards seen by then hold one.
                let seen = cards_seen(hand, turn, self.goldfish.on_the_play).min(population);
                let exact = (dealt.is_some() && keeps_all && *outcome == Outcome::Lands(1))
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
        let Some(dealt) = dealt.filter(|_| self.played.mulligan) else {
            return Ok(rows);
        };
        let table = mulligans(population, lands, &self.looks(dealt));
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
