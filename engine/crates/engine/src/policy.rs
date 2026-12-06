//! Policies that play whole games: choosers with a name and a version, as a run's record
//! names its seats. They know no game's rules: a search plays a game on through what the
//! game's rules give the engine.
//!
//! Each draws its random numbers from a stream of its own for each decision it makes,
//! found from the seed, its seat, and how many decisions it has made before. A game played
//! straight through and the same game replayed decision by decision from its log therefore
//! play alike: a replay tells a policy of each decision it answers for it, so the policy
//! counts its decisions and keeps what it learns from them as if it had made them.

use crate::choice::{Choice, Chooser, Decision};
use crate::rng::{Stream, Use};
use crate::state::{Game, PlayerId};

/// A seat's policy.
pub trait Policy: Chooser {
    /// The policy's name and version, as a run's record gives them.
    fn named(&self) -> (&'static str, &'static str);

    /// Learn of a decision of the seat's that was answered for the policy, with the place
    /// of the option chosen.
    fn told(&mut self, game: &Game, decision: &Decision, place: usize);
}

/// The stream for a seat's numbered decision.
fn stream(seed: u64, seat: PlayerId, decision: u64) -> Stream {
    Stream::new(seed, Use::Policies, (seat as u64) << 40 | decision)
}

/// A stream split from another, for a part of a decision that must not share its numbers.
fn split(stream: &mut Stream) -> Stream {
    let seed = u64::from(stream.word()) << 32 | u64::from(stream.word());
    Stream::new(seed, Use::Policies, 0)
}

/// Any option, each equally likely.
#[derive(Clone, Debug)]
pub struct Uniform {
    seed: u64,
    seat: PlayerId,
    decisions: u64,
}

impl Uniform {
    pub const NAME: &str = "random";
    pub const VERSION: &str = "1";

    pub fn new(seed: u64, seat: PlayerId) -> Self {
        Self {
            seed,
            seat,
            decisions: 0,
        }
    }
}

impl Chooser for Uniform {
    fn choose(&mut self, _: &Game, decision: &Decision) -> usize {
        let count = u32::try_from(decision.options.len()).unwrap_or(u32::MAX);
        let place = stream(self.seed, self.seat, self.decisions).below(count);
        self.decisions += 1;
        place as usize
    }
}

impl Policy for Uniform {
    fn named(&self) -> (&'static str, &'static str) {
        (Self::NAME, Self::VERSION)
    }

    fn told(&mut self, _: &Game, _: &Decision, _: usize) {
        self.decisions += 1;
    }
}

/// Search over hidden information: each option is tried in many games that fit what the
/// seat sees, played out at random, and the option that wins most is chosen.
///
/// A game that fits what the seat sees is the game with every card the seat cannot see
/// dealt again at random ([`Game::sample`]), so the search reads nothing hidden. A game
/// can be played on from a copy only where the game's rules allow it (`Rules::resumable`),
/// so the search keeps the last such copy, the root, and the seat's answers since. Each
/// playout starts from a sample of the root, gives those answers again, gives the option
/// tried at the decision asked, and then lets every seat choose at random to the game's
/// end or its last turn. A playout in which the answers since the root are no longer
/// offered, because a player at random took the game elsewhere, counts as a draw.
///
/// The budget is a number of playouts, never a time. It is spent by sequential halving
/// (Karnin, Koren, and Somekh, "Almost Optimal Exploration in Multi-Armed Bandits", 2013):
/// in each round every option still in play gets an equal share, and the half with the
/// fewer wins goes out, until one is left. A win counts 2, a draw or an unfinished game
/// 1, and a loss 0, so every comparison is of whole numbers and every build chooses alike.
/// A decision with no root, such as a mulligan before the first priority, takes the first
/// option.
#[derive(Clone, Debug)]
pub struct Search {
    seed: u64,
    seat: PlayerId,
    playouts: u32,
    turns: u32,
    decisions: u64,
    root: Option<Game>,
    since: Vec<Choice>,
}

impl Search {
    pub const NAME: &str = "search";
    pub const VERSION: &str = "1";

    /// A search that spends `playouts` on each decision and plays each out to the end of
    /// the game or until `turns` turns have begun.
    pub fn new(seed: u64, seat: PlayerId, playouts: u32, turns: u32) -> Self {
        Self {
            seed,
            seat,
            playouts,
            turns,
            decisions: 0,
            root: None,
            since: Vec::new(),
        }
    }

    /// The score of one playout of an option from the root, in half wins.
    fn playout(&self, root: &Game, since: &[Choice], tried: &Choice, stream: &mut Stream) -> u64 {
        let mut game = root.sample(self.seat, stream);
        let mut walk = Walk {
            seat: self.seat,
            given: since.iter().chain([tried]).cloned().collect(),
            off: false,
            stream: split(stream),
        };
        (game.rules.resume)(&mut game, &mut walk, self.turns);
        match game.winner() {
            _ if walk.off => 1,
            Some(winner) if winner == self.seat => 2,
            Some(_) => 0,
            None => 1,
        }
    }
}

impl Chooser for Search {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let mut stream = stream(self.seed, self.seat, self.decisions);
        let (root, since) = if (game.rules.resumable)(game, decision) {
            (Some(game), &[][..])
        } else {
            (self.root.as_ref(), &self.since[..])
        };
        let place = match root {
            Some(root) => {
                let score = |arm: usize, stream: &mut Stream| {
                    self.playout(root, since, &decision.options[arm], stream)
                };
                halving(decision.options.len(), self.playouts, &mut stream, score)
            }
            None => 0,
        };
        self.told(game, decision, place);
        place
    }
}

impl Policy for Search {
    fn named(&self) -> (&'static str, &'static str) {
        (Self::NAME, Self::VERSION)
    }

    fn told(&mut self, game: &Game, decision: &Decision, place: usize) {
        self.decisions += 1;
        if (game.rules.resumable)(game, decision) {
            self.root = Some(game.clone());
            self.since.clear();
        }
        self.since.push(decision.options[place].clone());
    }
}

/// Choose among `arms` with a budget of `playouts` by sequential halving: the arm whose
/// playouts scored most, the first among equals.
fn halving(
    arms: usize,
    playouts: u32,
    stream: &mut Stream,
    mut score: impl FnMut(usize, &mut Stream) -> u64,
) -> usize {
    let mut alive: Vec<usize> = (0..arms).collect();
    let rounds = arms.next_power_of_two().trailing_zeros().max(1) as usize;
    let (mut totals, mut counts) = (vec![0u64; arms], vec![0u64; arms]);
    while alive.len() > 1 {
        let share = (playouts as usize / (alive.len() * rounds)).max(1);
        for arm in &alive {
            for _ in 0..share {
                totals[*arm] += score(*arm, stream);
                counts[*arm] += 1;
            }
        }
        // The higher mean first, compared as fractions of whole numbers.
        alive.sort_by(|a, b| {
            let (left, right) = (totals[*b] * counts[*a], totals[*a] * counts[*b]);
            left.cmp(&right).then(a.cmp(b))
        });
        alive.truncate(alive.len().div_ceil(2));
    }
    alive[0]
}

/// How a playout chooses: the seat gives its answers since the root and then the option
/// tried, and after that every seat chooses at random.
struct Walk {
    seat: PlayerId,
    /// The seat's answers still to give, in order.
    given: Vec<Choice>,
    /// Whether an answer to give was not offered.
    off: bool,
    stream: Stream,
}

impl Chooser for Walk {
    fn choose(&mut self, _: &Game, decision: &Decision) -> usize {
        if decision.player == self.seat && !self.off && !self.given.is_empty() {
            let wanted = self.given.remove(0);
            match decision.options.iter().position(|option| *option == wanted) {
                Some(place) => return place,
                None => self.off = true,
            }
        }
        let count = u32::try_from(decision.options.len()).unwrap_or(u32::MAX);
        self.stream.below(count) as usize
    }
}
