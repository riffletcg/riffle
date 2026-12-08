//! What crosses for an event's top-cut odds: the game's points and tiebreakers, what the
//! projection assumes, and each player's chance of making the cut.

use crate::{Problem, Stamp};

choice! {
    /// A measure that orders players with equal points. Magic's read match-win and game-win
    /// shares: a player's points over the points of winning every match they played, and
    /// their game points (three for a game won, one for a game drawn) over three for every
    /// game they played. Flesh and Blood's read match-loss shares and cumulative match
    /// points. A bye counts as a match played, won two games to none, only where the game's
    /// scoring says it is played.
    pub enum Tiebreaker {
        /// The mean of the match-win shares of the player's opponents, each raised to the
        /// floor; Magic's OMW% and Pokémon's resistance.
        OpponentsMatchWin,
        /// The player's own game-win share, raised to the floor.
        GameWin,
        /// The mean of the game-win shares of the player's opponents, each raised to the floor.
        OpponentsGameWin,
        /// The mean of the opponents' own `opponents_match_win`, with the same floor.
        OpponentsOpponentsMatchWin,
        /// The player's wins weighed by round, the earliest weighing most, from 0 for none to
        /// 1 for a win every round: over the event's completed rounds 1 to R, the sum of
        /// 2^R − 2^(r−1) for each round r the player won, a bye among them, over that sum for
        /// every round. Flesh and Blood's CMP.
        CumulativeMatchPoints,
        /// The share of the matches the player played that they lost; a draw is not a loss.
        /// Lower is better. Flesh and Blood's MLP.
        MatchLoss,
        /// The mean of the match-loss shares of the player's opponents. Lower is better.
        OpponentsMatchLoss,
        /// The mean of the cumulative match points of the player's opponents.
        OpponentsCumulativeMatchPoints,
        /// A number drawn for each player from the event's seed, the same for every reader;
        /// the last step of Flesh and Blood's order. The odds of making a cut read no number:
        /// players level before it share the places left between them evenly.
        Random,
    }
}

impl Tiebreaker {
    /// Whether a greater value of the measure places a player higher.
    pub fn higher_is_better(self) -> bool {
        !matches!(self, Self::MatchLoss | Self::OpponentsMatchLoss)
    }
}

record! {
    /// One tiebreaker and the least share it counts for a player.
    pub struct TiebreakerRule {
        /// The measure.
        pub tiebreaker: Tiebreaker,
        /// The least share counted, from 0 to 1, such as 0.33 for Magic's opponents.
        pub floor: f64,
    }
}

record! {
    /// How a game scores a Swiss event: points for a match won, a match drawn, and a bye,
    /// whether a bye counts as a match played, and the tiebreakers that order equal points,
    /// first to last. A match lost is worth none.
    pub struct Scoring {
        /// The points for a match won.
        pub win: u32,
        /// The points for a match drawn.
        pub draw: u32,
        /// The points for a bye.
        pub bye: u32,
        /// Whether a bye counts as a match played, won two games to none, in the shares the
        /// tiebreakers read: true for Magic, false for Flesh and Blood.
        pub bye_is_played: bool,
        /// The tiebreakers, in the order they are read.
        pub tiebreakers: Vec<TiebreakerRule>,
    }
}

record! {
    /// How a game scores a Swiss event, as its publisher's tournament rules set it.
    pub struct GameScoring {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The game's scoring; absent when the game is unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub scoring: Option<Scoring>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// The Swiss rounds and top cut a game's tournament rules recommend for a number of
    /// players, which an organiser may change.
    pub struct EventPlan {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The Swiss rounds; 0 when the game is unknown.
        pub rounds: u32,
        /// How many players make the top cut; absent for no cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub cut: Option<u32>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// The chances of each result of a match, seen from the table's first player. They are
    /// shares from 0 to 1 that add up to 1.
    pub struct MatchRates {
        /// The chance the first player wins.
        pub win: f64,
        /// The chance of a draw.
        pub draw: f64,
        /// The chance the first player loses.
        pub loss: f64,
    }
}

record! {
    /// What a projection of an event's remaining rounds is given besides its standings.
    pub struct Projection {
        /// How the game scores the event.
        pub scoring: Scoring,
        /// The Swiss rounds still to play, the round in progress among them.
        pub rounds: u32,
        /// How many players make the cut.
        pub cut: u32,
        /// The chances of each result of a match; absent for even chances of winning and
        /// losing and none of drawing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub rates: Option<MatchRates>,
        /// The player whose chances after each result of this round are asked for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub player: Option<String>,
        /// How many times the event is played out when it has too many outcomes to count.
        pub runs: u32,
        /// The seed of those runs: equal seeds give equal answers on every host.
        pub seed: u32,
    }
}

choice! {
    /// How a projection's chances were found.
    pub enum CutMethod {
        /// Every outcome of the remaining matches was counted, so the chances are exact.
        Exact,
        /// The event was played out many times at random, so the chances are estimates with
        /// a standard error.
        MonteCarlo,
    }
}

record! {
    /// A chance of making the cut, and its standard error when it was estimated.
    pub struct CutChance {
        /// The chance, from 0 to 1.
        pub chance: f64,
        /// The standard error of an estimate; absent when the chance is exact.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub error: Option<f64>,
    }
}

record! {
    /// One player's chance of making the cut.
    pub struct PlayerCut {
        /// The player's id.
        pub player: String,
        /// The chance.
        pub cut: CutChance,
    }
}

record! {
    /// A player's chance of making the cut after each result of the match they play this
    /// round. A draw agreed by both players is one such result.
    pub struct IfPlayed {
        /// The player's id.
        pub player: String,
        /// The opponent's id.
        pub opponent: String,
        /// The chance after a win.
        pub win: CutChance,
        /// The chance after a draw.
        pub draw: CutChance,
        /// The chance after a loss.
        pub loss: CutChance,
    }
}

record! {
    /// Each player's chance of making an event's cut, and the asked player's after each
    /// result of this round.
    pub struct CutOdds {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// How the chances were found.
        pub method: CutMethod,
        /// Each player's chance, in the order of the standings now; empty when there is a
        /// problem.
        pub players: Vec<PlayerCut>,
        /// The asked player's chances after each result of this round; absent when no player
        /// was asked for or the player has no opponent this round.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub this_round: Option<IfPlayed>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
