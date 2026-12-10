//! Policies that play whole games: choosers with a name and a version, as a run's record
//! names its seats. They know no game's rules: a search plays a game on through what the
//! game's rules give the engine.
//!
//! Each draws its random numbers from a stream of its own for each decision it makes,
//! found from the seed, its seat, and how many decisions it has made before. A game played
//! straight through and the same game replayed decision by decision from its log therefore
//! play alike: a replay tells a policy of each decision it answers for it, so the policy
//! counts its decisions and keeps what it learns from them as if it had made them.
//!
//! A policy is built by name and version with [`build`], from the engine's own
//! ([`POLICIES`]) and the pilots a game gives beside them, so a matchup, a playtest, and
//! the bindings seat the same policies alike. A parameter not given takes the policy's
//! default, when it has one.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::choice::{Choice, Chooser, Decision, Random};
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

/// What a policy is given beyond its name and version, such as a search's playouts.
pub type Params = serde_json::Map<String, Value>;

/// Where a policy sits: the seed its streams are found from, its seat, and the turns a
/// game lasts at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seated {
    pub seed: u64,
    pub seat: PlayerId,
    pub turns: u32,
}

/// A policy that can be built by name and version.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub name: &'static str,
    pub version: &'static str,
    /// What it does, in a sentence, as the experiment schema describes it.
    pub about: &'static str,
    /// The parameters it takes, by name.
    pub params: &'static [&'static str],
    /// The values it gives the parameters it is not given, by name.
    pub defaults: fn() -> Params,
    /// The policy for a seat, or `None` when the parameters do not fit it.
    pub build: fn(&Params, Seated) -> Option<Box<dyn Policy>>,
}

impl Known {
    /// The parameters it is built with: those given, and its default for each one not given.
    pub fn completed(&self, given: &Params) -> Params {
        let mut params = (self.defaults)();
        params.extend(given.clone());
        params
    }
}

/// The engine's own policies, which can play a seat of any game.
pub const POLICIES: [Known; 3] = [Uniform::KNOWN, Search::KNOWN, Ismcts::KNOWN];

/// The policy with the name given, at the version given or, with none, the one there is,
/// from the engine's own and a game's `pilots`.
pub fn find(name: &str, version: Option<&str>, pilots: &[Known]) -> Option<Known> {
    let mut known = POLICIES.iter().chain(pilots);
    known
        .find(|known| known.name == name && version.is_none_or(|v| v == known.version))
        .copied()
}

/// The policy with the name given, at the version given or, with none, the one there is,
/// from the engine's own and a game's `pilots`, for a seat, built with its defaults for
/// the parameters not given. `None` when there is no such policy or its parameters do not
/// fit it.
pub fn build(
    name: &str,
    version: Option<&str>,
    params: &Params,
    seated: Seated,
    pilots: &[Known],
) -> Option<Box<dyn Policy>> {
    let found = find(name, version, pilots)?;
    (found.build)(&found.completed(params), seated)
}

/// The policies a seat can be played by, as a refusal lists them: each one's name, version,
/// parameters, and the defaults of those it has defaults for.
pub fn listed(pilots: &[Known]) -> Value {
    let known = POLICIES.iter().chain(pilots);
    let listed = known.map(|known| {
        json!({
            "name": known.name,
            "version": known.version,
            "params": known.params,
            "defaults": (known.defaults)(),
        })
    });
    Value::Array(listed.collect())
}

/// A policy's parameters read into the shape it takes, or `None` when they do not fit it.
pub fn read<T: DeserializeOwned>(params: &Params) -> Option<T> {
    serde_json::from_value(Value::Object(params.clone())).ok()
}

/// A search's budget.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Budget {
    playouts: u32,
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
    /// It takes no parameters.
    pub const KNOWN: Known = Known {
        name: Self::NAME,
        version: Self::VERSION,
        about: "Makes every choice at random, each option equally likely.",
        params: &[],
        defaults: Params::new,
        build: |params, seated| {
            let policy: Box<dyn Policy> = Box::new(Self::new(seated.seed, seated.seat));
            params.is_empty().then_some(policy)
        },
    };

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
        let count = crate::saturate(decision.options.len());
        let place = Stream::decision(self.seed, self.seat, self.decisions).below(count);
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

/// The playouts a search spends on each decision, at least one.
fn budget(params: &Params) -> Option<u32> {
    let budget: Budget = read(params)?;
    (budget.playouts > 0).then_some(budget.playouts)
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
    rooted: Rooted,
}

impl Search {
    pub const NAME: &str = "search";
    pub const VERSION: &str = "1";
    /// It takes its playouts for each decision, at least one, and plays each out for as
    /// many turns as the game lasts.
    pub const KNOWN: Known = Known {
        name: Self::NAME,
        version: Self::VERSION,
        about: "Samples what it cannot see and plays each option out at random, spending its \
                playouts on each decision, and takes the option that wins most.",
        params: &["playouts"],
        defaults: Params::new,
        build: |params, seated| {
            let search = Self::new(seated.seed, seated.seat, budget(params)?, seated.turns);
            Some(Box::new(search))
        },
    };

    /// A search that spends `playouts` on each decision and plays each out to the end of
    /// the game or until `turns` turns have begun.
    pub fn new(seed: u64, seat: PlayerId, playouts: u32, turns: u32) -> Self {
        Self {
            seed,
            seat,
            playouts,
            turns,
            rooted: Rooted::default(),
        }
    }

    /// The score of one playout of an option from the root, in half wins.
    fn playout(&self, root: &Game, since: &[Choice], tried: &Choice, stream: &mut Stream) -> u64 {
        let mut game = root.sample(self.seat, stream);
        let mut walk = Walk {
            given: Given::new(self.seat, since.iter().chain([tried]).cloned().collect()),
            random: Random(stream.split(Use::Policies)),
        };
        (game.rules.resume)(&mut game, &mut walk, self.turns);
        if walk.given.off {
            return 1;
        }
        score(&game, self.seat)
    }
}

impl Chooser for Search {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let mut stream = Stream::decision(self.seed, self.seat, self.rooted.decisions);
        let place = match self.rooted.from(game, decision) {
            Some((root, since)) => {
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
        self.rooted.told(game, decision, place);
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

/// A seat's score at the end of a playout, in half wins: 2 for a win, 0 for a loss or for
/// having left the game, and 1 for a draw or a game unfinished at its last turn.
fn score(game: &Game, seat: PlayerId) -> u64 {
    match game.winner() {
        Some(winner) if winner == seat => 2,
        Some(_) => 0,
        None if game.player(seat).lost => 0,
        None => 1,
    }
}

/// Where a search plays its games from: the last copy of the game that can be played on
/// (`Rules::resumable`), the root, with the seat's answers since, and how many decisions
/// the seat has made.
#[derive(Clone, Debug, Default)]
struct Rooted {
    decisions: u64,
    root: Option<Game>,
    since: Vec<Choice>,
}

impl Rooted {
    /// The game a decision is searched from, and the seat's answers to give again before
    /// it: the game asked where it can be played on, and otherwise the root. `None` before
    /// there is a root.
    fn from<'a>(&'a self, game: &'a Game, decision: &Decision) -> Option<(&'a Game, &'a [Choice])> {
        if (game.rules.resumable)(game, decision) {
            return Some((game, &[]));
        }
        self.root.as_ref().map(|root| (root, &self.since[..]))
    }

    /// Learn of the seat's answer to a decision.
    fn told(&mut self, game: &Game, decision: &Decision, place: usize) {
        self.decisions += 1;
        if (game.rules.resumable)(game, decision) {
            self.root = Some(game.clone());
            self.since.clear();
        }
        self.since.push(decision.options[place].clone());
    }
}

/// A seat's answers, given again in order in a game played from the root.
#[derive(Clone, Debug)]
struct Given {
    seat: PlayerId,
    answers: Vec<Choice>,
    next: usize,
    /// Whether an answer to give was not offered, so the game went elsewhere.
    off: bool,
}

impl Given {
    fn new(seat: PlayerId, answers: Vec<Choice>) -> Self {
        Self {
            seat,
            answers,
            next: 0,
            off: false,
        }
    }

    /// The place of the seat's next answer, when the decision is the seat's and an answer
    /// is left to give. An answer not offered sends the game off its course, and none is
    /// given after it.
    fn answer(&mut self, decision: &Decision) -> Option<usize> {
        if decision.player != self.seat || self.off || self.next == self.answers.len() {
            return None;
        }
        let wanted = &self.answers[self.next];
        let place = decision.options.iter().position(|option| option == wanted);
        self.next += 1;
        self.off = place.is_none();
        place
    }

    /// Whether every answer has been given as it was.
    fn given(&self) -> bool {
        !self.off && self.next == self.answers.len()
    }
}

/// How a search's playout chooses: the seat gives its answers since the root and then the
/// option tried, and after that every seat chooses at random.
struct Walk {
    given: Given,
    random: Random,
}

impl Chooser for Walk {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let given = self.given.answer(decision);
        given.unwrap_or_else(|| self.random.choose(game, decision))
    }
}

/// Information set Monte Carlo tree search, from the seat's point of view (Cowling, Powley,
/// and Whitehouse, "Information Set Monte Carlo Tree Search", IEEE Transactions on
/// Computational Intelligence and AI in Games 4(2), 2012), with sequential halving at the
/// root (Pepels, Cazenave, Winands, and Lanctot, "Minimizing Simple and Cumulative Regret in
/// Monte-Carlo Tree Search", Computer Games Workshop at ECAI, 2014).
///
/// Each playout tries an option of the decision asked from a sample of the root, as a
/// [`Search`] playout does, the options sharing the budget by sequential halving, so the
/// search reads nothing hidden. Where a search then plays on at random, this one goes down
/// a tree of the decisions that follow, every seat's, shared by all the playouts: a node
/// for each answer after the answers before it. Each seat chooses among the answers this
/// sample offers the one with the highest upper confidence bound for that seat (UCB1:
/// Auer, Cesa-Bianchi, and Fischer, "Finite-time Analysis of the Multiarmed Bandit
/// Problem", 2002); the playout adds an answer the tree does not yet hold, chosen at
/// random, and plays on at random to the game's end or its last turn. Every node it went
/// through counts the playout and the score of the seat that chose it, in half wins as a
/// search counts them. An answer's bound counts the playouts in which it was offered, not
/// those through the node above it, since a sample need not offer every answer. So an
/// option that needs further answers to be good, such as a spell and then its target, is
/// valued by the answers the tree finds for it rather than by answers at random. A playout
/// in which the seat's answers since the root are no longer offered counts as a draw, as a
/// search's does, and is left out of the tree.
///
/// The budget is a number of playouts, as a search's is, so the two compare at equal cost.
/// The bound is reckoned in whole numbers ([`bound`]), so every build chooses alike. A
/// decision with no root takes the first option.
#[derive(Clone, Debug)]
pub struct Ismcts {
    seed: u64,
    seat: PlayerId,
    playouts: u32,
    turns: u32,
    rooted: Rooted,
}

impl Ismcts {
    pub const NAME: &str = "ismcts";
    pub const VERSION: &str = "1";
    /// It takes its playouts for each decision, at least one, and plays each out for as
    /// many turns as the game lasts.
    pub const KNOWN: Known = Known {
        name: Self::NAME,
        version: Self::VERSION,
        about: "Information set Monte Carlo tree search: samples what it cannot see and grows \
                one tree over every seat's decisions, spending its playouts on each decision, \
                and takes the option the most playouts went through.",
        params: &["playouts"],
        defaults: Params::new,
        build: |params, seated| {
            let search = Self::new(seated.seed, seated.seat, budget(params)?, seated.turns);
            Some(Box::new(search))
        },
    };

    /// A tree search that spends `playouts` on each decision and plays each out to the end
    /// of the game or until `turns` turns have begun.
    pub fn new(seed: u64, seat: PlayerId, playouts: u32, turns: u32) -> Self {
        Self {
            seed,
            seat,
            playouts,
            turns,
            rooted: Rooted::default(),
        }
    }

    /// Grow the tree by one playout of an option from a sample of the root, and return its
    /// score in half wins.
    fn playout(
        &self,
        root: &Game,
        since: &[Choice],
        tried: &Choice,
        tree: &mut Tree,
        stream: &mut Stream,
    ) -> u64 {
        let mut game = root.sample(self.seat, stream);
        let mut descent = Descent {
            given: Given::new(self.seat, since.iter().chain([tried]).cloned().collect()),
            random: Random(stream.split(Use::Policies)),
            tree,
            at: At::Before,
            path: Vec::new(),
        };
        (game.rules.resume)(&mut game, &mut descent, self.turns);
        if descent.given.off {
            return 1;
        }
        for (node, seat) in descent.path {
            let node = &mut descent.tree.nodes[node];
            node.visits += 1;
            node.score += score(&game, seat);
        }
        score(&game, self.seat)
    }
}

impl Chooser for Ismcts {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let mut stream = Stream::decision(self.seed, self.seat, self.rooted.decisions);
        let place = match self.rooted.from(game, decision) {
            Some((root, since)) => {
                let mut tree = Tree::default();
                let score = |arm: usize, stream: &mut Stream| {
                    self.playout(root, since, &decision.options[arm], &mut tree, stream)
                };
                halving(decision.options.len(), self.playouts, &mut stream, score)
            }
            None => 0,
        };
        self.told(game, decision, place);
        place
    }
}

impl Policy for Ismcts {
    fn named(&self) -> (&'static str, &'static str) {
        (Self::NAME, Self::VERSION)
    }

    fn told(&mut self, game: &Game, decision: &Decision, place: usize) {
        self.rooted.told(game, decision, place);
    }
}

/// A tree search's tree: node 0 is the decision asked, each node below it an option tried,
/// and every other node an answer after the answers above it.
#[derive(Debug)]
struct Tree {
    nodes: Vec<Node>,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            nodes: vec![Node::default()],
        }
    }
}

#[derive(Debug, Default)]
struct Node {
    /// The answers given from here, each with its node.
    children: Vec<(Choice, usize)>,
    /// The playouts through this answer, and their score in half wins for the seat that
    /// gave it.
    visits: u64,
    score: u64,
    /// The playouts that offered this answer where it could be given.
    offered: u64,
}

impl Tree {
    /// The node of an answer given from a node, if the tree holds it.
    fn child(&self, node: usize, answer: &Choice) -> Option<usize> {
        let children = &self.nodes[node].children;
        let found = children.iter().find(|(choice, _)| choice == answer);
        found.map(|(_, child)| *child)
    }

    /// The node of an answer given from a node, added if the tree does not hold it.
    fn reach(&mut self, node: usize, answer: &Choice) -> usize {
        self.child(node, answer)
            .unwrap_or_else(|| self.add(node, answer.clone()))
    }

    /// Add a node for an answer given from a node.
    fn add(&mut self, node: usize, answer: Choice) -> usize {
        let child = self.nodes.len();
        self.nodes.push(Node::default());
        self.nodes[node].children.push((answer, child));
        child
    }

    /// Choose at a node: an answer offered that the tree does not hold, added at random,
    /// or else the one with the highest bound. Returns the place chosen among the options,
    /// its node, and whether the node is new.
    fn descend(
        &mut self,
        node: usize,
        decision: &Decision,
        stream: &mut Stream,
    ) -> (usize, usize, bool) {
        let held: Vec<Option<usize>> = (decision.options.iter())
            .map(|option| self.child(node, option))
            .collect();
        for child in held.iter().flatten() {
            self.nodes[*child].offered += 1;
        }
        let new: Vec<usize> = (0..held.len())
            .filter(|place| held[*place].is_none())
            .collect();
        if !new.is_empty() {
            let count = crate::saturate(new.len());
            let place = new[stream.below(count) as usize];
            let child = self.add(node, decision.options[place].clone());
            self.nodes[child].offered = 1;
            return (place, child, true);
        }
        let children: Vec<usize> = held.into_iter().flatten().collect();
        let bounds: Vec<u64> = (children.iter())
            .map(|child| bound(&self.nodes[*child]))
            .collect();
        let place = first_greatest(&bounds);
        (place, children[place], false)
    }
}

/// The place of the greatest value, the first among equals.
fn first_greatest(values: &[u64]) -> usize {
    let mut best = 0;
    for (place, value) in values.iter().enumerate() {
        if *value > values[best] {
            best = place;
        }
    }
    best
}

/// The exploration constant of the bound, as a fraction: 0.7, as Cowling, Powley, and
/// Whitehouse used for their games, times √(ln 2), since [`bound`] takes its logarithm to
/// base 2 and √(ln x) is √(ln 2) √(log₂ x).
const EXPLORATION: (u64, u64) = (583, 1000);

/// An answer's upper confidence bound, with 32 bits after the point: its mean score as a
/// share of a win, plus c √(ln offered / visits). Whole numbers alone are used, so the
/// bound is the same on every machine.
fn bound(node: &Node) -> u64 {
    let Some(mean) = (node.score << 31).checked_div(node.visits) else {
        return u64::MAX;
    };
    let spread = ((u128::from(log2(node.offered)) << 48) / u128::from(node.visits)).isqrt();
    let spread = u64::try_from(spread).unwrap_or(u64::MAX >> 16);
    mean + EXPLORATION.0 * spread / EXPLORATION.1
}

/// The base-2 logarithm of a whole number above zero, with 16 bits after the point, found
/// a bit at a time by squaring (the method of Knuth, The Art of Computer Programming,
/// volume 1, section 1.2.2, exercise 25).
fn log2(number: u64) -> u64 {
    let whole = number.ilog2();
    // The number over 2^whole, from 1 up to 2, with 31 bits after the point.
    let mut fraction = if whole > 31 {
        number >> (whole - 31)
    } else {
        number << (31 - whole)
    };
    let mut log = u64::from(whole) << 16;
    for bit in (0..16).rev() {
        fraction = (fraction * fraction) >> 31;
        if fraction >= 1 << 32 {
            fraction >>= 1;
            log |= 1 << bit;
        }
    }
    log
}

/// Where a tree search's playout is: giving the seat's answers since the root and the
/// option tried, in the tree at a node, or past the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Before,
    Node(usize),
    Past,
}

/// How a tree search's playout chooses: the seat gives its answers since the root and the
/// option tried, every seat then chooses down the tree below that option, and after the
/// first node added every seat chooses at random.
struct Descent<'a> {
    given: Given,
    random: Random,
    tree: &'a mut Tree,
    at: At,
    /// The nodes the playout went through, each with the seat that chose it.
    path: Vec<(usize, PlayerId)>,
}

impl Chooser for Descent<'_> {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        if let Some(place) = self.given.answer(decision) {
            if self.given.given() {
                let tried = self.tree.reach(0, &decision.options[place]);
                self.path.push((tried, decision.player));
                self.at = At::Node(tried);
            }
            return place;
        }
        let At::Node(node) = self.at else {
            return self.random.choose(game, decision);
        };
        let (place, child, new) = self.tree.descend(node, decision, &mut self.random.0);
        self.path.push((child, decision.player));
        self.at = if new { At::Past } else { At::Node(child) };
        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEATED: Seated = Seated {
        seed: 3,
        seat: 1,
        turns: 9,
    };

    fn params(value: Value) -> Params {
        match value {
            Value::Object(params) => params,
            _ => unreachable!("parameters are an object"),
        }
    }

    fn named(
        name: &str,
        version: Option<&str>,
        given: Value,
    ) -> Option<(&'static str, &'static str)> {
        let policy = build(name, version, &params(given), SEATED, &[]);
        policy.map(|policy| policy.named())
    }

    #[test]
    fn a_policy_is_built_by_its_name_and_version_with_the_parameters_it_takes() {
        assert_eq!(named("random", Some("1"), json!({})), Some(("random", "1")));
        assert_eq!(named("random", None, json!({})), Some(("random", "1")));
        let budget = json!({"playouts": 4});
        assert_eq!(
            named("search", Some("1"), budget.clone()),
            Some(("search", "1"))
        );
        assert_eq!(named("ismcts", Some("1"), budget), Some(("ismcts", "1")));

        assert_eq!(named("greedy", None, json!({})), None);
        assert_eq!(named("random", Some("2"), json!({})), None);
        assert_eq!(named("random", None, json!({"playouts": 4})), None);
        assert_eq!(named("search", None, json!({})), None);
        assert_eq!(named("search", None, json!({"playouts": 0})), None);
        assert_eq!(named("ismcts", None, json!({})), None);
        assert_eq!(
            named("search", None, json!({"playouts": 4, "depth": 2})),
            None
        );
    }

    #[test]
    fn a_games_pilot_is_built_beside_the_engines_policies_and_listed_with_them() {
        const IDLE: Known = Known {
            name: "idle",
            version: "1",
            about: "Plays as random does.",
            params: &[],
            defaults: Params::new,
            build: |_, seated| (Uniform::KNOWN.build)(&Params::new(), seated),
        };
        let pilot = build("idle", Some("1"), &Params::new(), SEATED, &[IDLE]);
        assert!(pilot.is_some());
        assert!(build("idle", None, &Params::new(), SEATED, &[]).is_none());
        let names: Vec<_> = listed(&[IDLE])
            .as_array()
            .unwrap()
            .iter()
            .map(|known| known["name"].clone())
            .collect();
        assert_eq!(names, ["random", "search", "ismcts", "idle"]);
        assert_eq!(listed(&[])[1]["params"], json!(["playouts"]));
    }

    #[test]
    fn the_logarithm_and_the_bound_are_reckoned_in_whole_numbers() {
        assert_eq!(log2(1), 0);
        assert_eq!(log2(2), 1 << 16);
        assert_eq!(log2(1 << 40), 40 << 16);
        // log2(3) = 1.584963 and log2(1000) = 9.965784, cut to 16 bits after the point.
        assert_eq!(log2(3), 103_872);
        assert_eq!(log2(1000), 653_117);

        let node = |visits, score, offered| Node {
            visits,
            score,
            offered,
            ..Node::default()
        };
        assert_eq!(
            bound(&node(0, 0, 1)),
            u64::MAX,
            "an answer not yet tried comes first"
        );
        // A playout offered once has no spread: its bound is its mean, a draw here.
        assert_eq!(bound(&node(1, 1, 1)), 1 << 31);
        // Two wins in two, offered four times: 1 + 0.583 √(2 / 2), to 32 bits.
        assert_eq!(bound(&node(2, 4, 4)), (1 << 32) + 583 * (1 << 32) / 1000);
        assert!(
            bound(&node(4, 4, 16)) > bound(&node(4, 4, 8)),
            "the less tried rises"
        );
        assert_eq!(first_greatest(&[3, 5, 5, 1]), 1);
    }
}
