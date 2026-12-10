//! A game kept in memory and played one decision at a time: the environment a learner
//! trains in, shaped on PettingZoo's AEC interface (<https://pettingzoo.farama.org/api/aec/>):
//! [`Environment::reset`], [`Environment::agent_selection`], [`Environment::observe`],
//! [`Environment::step`], and [`Environment::last`], with each seat's rewards.
//!
//! The environment of [`super::reset`] and [`super::step`] replays a game's log from its
//! seed at every step, so its state is small and can be kept anywhere, and a game of `d`
//! decisions costs `d²` of them. This one keeps the game: it is played on a thread of its
//! own, which stops at each decision put to a person until the environment answers it,
//! and the environment holds a copy of the game as it stands there. A step costs the play
//! from one person's decision to the next. A browser has no thread to stop, so this
//! environment is native only.
//!
//! A table is set up as for the replayed environment, and the two play the same game from
//! the same seed, table, and answers. A seat played by a person is the learner's to
//! answer; a seat played by a policy answers at once.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use serde::Serialize;
use serde_json::json;

use super::{Encoding, Observed, Sitting, Table, play, plays, sit};
use crate::choice::{Chooser, Decision};
use crate::played::Played;
use crate::policy::Policy;
use crate::problem::Problem;
use crate::state::{Game, PlayerId};
use crate::view::View;

/// A game played on its own thread, kept between the decisions put to a person.
pub struct Environment {
    encoding: &'static Encoding,
    /// The game as it stands: at the decision put to a person, or over.
    game: Game,
    asking: Option<Decision>,
    /// The decisions the people at the table have answered.
    answered: usize,
    /// Where the answers go to the game's thread, until the game is over.
    answers: Option<Sender<usize>>,
    stands: Receiver<Stands>,
    thread: Option<JoinHandle<()>>,
}

/// What a seat has at a point of the game, as PettingZoo's `last()` gives it for the seat
/// to act.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Last {
    pub observed: Observed,
    /// The seat's reward so far: 1 for a win, -1 for a loss, and 0 otherwise.
    pub reward: i32,
    /// Whether the seat's game has ended: it is over, or the seat has left it.
    pub terminated: bool,
    /// Whether the game stopped at its last turn with the seat still in it.
    pub truncated: bool,
}

/// Where a game played on its thread stands, as the thread tells the environment.
enum Stands {
    /// A person is asked to decide, in the game as it is.
    Asking(Box<Game>, Decision),
    Over(Box<Game>),
    /// The table could not be set up, or the engine failed.
    Refused(Problem),
}

/// What a game's thread unwinds with when its environment is dropped, so it stops at once.
struct Dropped;

impl Environment {
    /// Deal a game of the game given, encoded by `encoding`, and play it until a person
    /// must decide or it ends. A table, its decks, or its policies are refused as
    /// [`super::reset`] refuses them.
    pub fn reset(
        played: impl Into<Played>,
        encoding: &'static Encoding,
        seed: u64,
        table: Table,
    ) -> Result<Self, Problem> {
        let played = played.into();
        plays(played.rules, table.game.as_deref())?;
        plays(played.rules, Some(encoding.game))?;
        let (answers, answered) = mpsc::channel();
        let (told, stands) = mpsc::channel();
        let thread = thread::spawn(move || {
            let played_out = panic::catch_unwind(AssertUnwindSafe(|| {
                let Sitting {
                    decks,
                    sideboards,
                    seats,
                } = match sit(played, seed, &table) {
                    Ok(sitting) => sitting,
                    Err(problem) => return Stands::Refused(problem),
                };
                let mut remote = Remote {
                    seats,
                    answers: answered,
                    told: &told,
                };
                let dealt = (&decks[..], &sideboards[..]);
                let game = play(played.rules, &table, dealt, seed, &mut remote);
                Stands::Over(Box::new(game))
            }));
            let last = match played_out {
                Ok(stands) => stands,
                // A game whose environment was dropped has no one to tell.
                Err(said) if said.is::<Dropped>() => return,
                Err(said) => Stands::Refused(failed(&*said)),
            };
            let _ = told.send(last);
        });
        let (game, asking) = next(&stands)?;
        Ok(Self {
            encoding,
            game,
            asking,
            answered: 0,
            answers: Some(answers),
            stands,
            thread: Some(thread),
        })
    }

    /// The seat asked to decide; `None` once the game is over.
    pub fn agent_selection(&self) -> Option<PlayerId> {
        self.asking.as_ref().map(|decision| decision.player)
    }

    /// The decision put to the seat asked, with all its options.
    pub fn asking(&self) -> Option<&Decision> {
        self.asking.as_ref()
    }

    /// The game as a seat sees it, or `None` for a seat not at the table.
    pub fn view(&self, seat: PlayerId) -> Option<View> {
        (seat < self.game.players().len()).then(|| self.game.view(seat))
    }

    /// A seat's observation in its game's encoding, with its mask set when it is asked to
    /// decide; `None` for a seat not at the table.
    pub fn observe(&self, seat: PlayerId) -> Option<Observed> {
        let observed = |seat| {
            self.encoding
                .observe(&self.game, seat, self.asking.as_ref())
        };
        (seat < self.game.players().len()).then(|| observed(seat))
    }

    /// Answer the decision put to the seat asked with the option at `action`, which its
    /// mask must allow, and play on until a person must decide again or the game ends.
    pub fn step(&mut self, action: usize) -> Result<(), Problem> {
        let Some(decision) = &self.asking else {
            let params = [("decisions", json!(self.answered))];
            return Err(Problem::new("engine.game_over", &params));
        };
        let allowed = decision.options.len().min(self.encoding.actions);
        if action >= allowed {
            let params = [("action", json!(action)), ("options", json!(allowed))];
            return Err(Problem::new("engine.action_invalid", &params));
        }
        let sent = self.answers.as_ref().map(|answers| answers.send(action));
        if !matches!(sent, Some(Ok(()))) {
            return Err(failed(&"the game's thread has stopped"));
        }
        (self.game, self.asking) = next(&self.stands)?;
        self.answered += 1;
        if self.asking.is_none() {
            self.answers = None;
        }
        Ok(())
    }

    /// Each seat's reward so far: 1 for the winner, -1 for a seat that has lost or left,
    /// and 0 for the rest. A reward comes only when a seat's game ends, so a wrapper that
    /// gives a reward at each step gives a seat the change since its last.
    pub fn rewards(&self) -> Vec<i32> {
        let winner = self.game.winner();
        let reward = |seat: PlayerId| match winner {
            Some(winner) if winner == seat => 1,
            _ if self.game.player(seat).lost => -1,
            _ => 0,
        };
        (0..self.game.players().len()).map(reward).collect()
    }

    /// What a seat has now: its observation, its reward, and whether its game has ended
    /// or stopped at the last turn; `None` for a seat not at the table. PettingZoo's
    /// `last()` is this for [`Environment::agent_selection`].
    pub fn last(&self, seat: PlayerId) -> Option<Last> {
        let observed = self.observe(seat)?;
        let lost = self.game.player(seat).lost;
        let ended = self.asking.is_none();
        Some(Last {
            observed,
            reward: self.rewards()[seat],
            terminated: lost || self.game.over(),
            truncated: ended && !lost && !self.game.over(),
        })
    }

    /// The game as it stands.
    pub fn game(&self) -> &Game {
        &self.game
    }
}

impl Drop for Environment {
    fn drop(&mut self) {
        // With no answer to come, a game waiting for one unwinds and its thread ends.
        self.answers = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The engine's failure on a game's thread, with what it said.
fn failed(said: &(dyn Any + Send)) -> Problem {
    let reason = (said.downcast_ref::<&str>().copied())
        .or_else(|| said.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("the game's thread stopped");
    Problem::new("engine.failed", &[("reason", json!(reason))])
}

/// Wait for the game's thread to say where the game stands next.
fn next(stands: &Receiver<Stands>) -> Result<(Game, Option<Decision>), Problem> {
    match stands.recv() {
        Ok(Stands::Asking(game, decision)) => Ok((*game, Some(decision))),
        Ok(Stands::Over(game)) => Ok((*game, None)),
        Ok(Stands::Refused(problem)) => Err(problem),
        Err(_) => Err(failed(&"the game's thread has stopped")),
    }
}

/// How the game's thread chooses: a seat's policy at once, and a person by telling the
/// environment the game and the decision and waiting for its answer.
struct Remote<'a> {
    seats: Vec<Option<Box<dyn Policy>>>,
    answers: Receiver<usize>,
    told: &'a Sender<Stands>,
}

impl Chooser for Remote<'_> {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        if let Some(policy) = &mut self.seats[decision.player] {
            return policy.choose(game, decision);
        }
        let asking = Stands::Asking(Box::new(game.clone()), decision.clone());
        let answer = self
            .told
            .send(asking)
            .ok()
            .and_then(|()| self.answers.recv().ok());
        answer.unwrap_or_else(|| panic::resume_unwind(Box::new(Dropped)))
    }
}
