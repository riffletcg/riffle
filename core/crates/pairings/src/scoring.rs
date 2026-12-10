//! Each game's scoring and recommended event plans, as its publisher's tournament rules set
//! them: one record per game, which standings, pairing, and the odds of making a cut read.
//!
//! Magic follows the Magic Tournament Rules: appendix C for points and tiebreakers, and
//! appendix E for rounds and cuts. Flesh and Blood follows Legend Story Studios' Tournament
//! Rules and Policy: appendix A.4 for points and tiebreakers, and the single-day table of
//! appendix A.2 for rounds and cuts.

use riffle_core_api::{
    Code, EventPlan, GameScoring, Problem, Scoring, Stamp, Tiebreaker, TiebreakerRule, Value,
};

/// The least share Magic counts for a player's own or an opponent's match-win and game-win
/// shares (MTR appendix C).
const MAGIC_FLOOR: f64 = 0.33;

/// A game's scoring, by its id.
fn of(game: &str) -> Option<Scoring> {
    let rule = |tiebreaker, floor| TiebreakerRule { tiebreaker, floor };
    match game {
        // Three points a match won or a bye, which counts as a match won two games to none,
        // and one a match drawn.
        "mtg" => Some(Scoring {
            win: 3,
            draw: 1,
            bye: 3,
            bye_is_played: true,
            tiebreakers: vec![
                rule(Tiebreaker::OpponentsMatchWin, MAGIC_FLOOR),
                rule(Tiebreaker::GameWin, MAGIC_FLOOR),
                rule(Tiebreaker::OpponentsGameWin, MAGIC_FLOOR),
            ],
        }),
        // One point a match won or a bye, none a match drawn; a bye is a round not played,
        // and the last step is random selection.
        "fab" => Some(Scoring {
            win: 1,
            draw: 0,
            bye: 1,
            bye_is_played: false,
            tiebreakers: vec![
                rule(Tiebreaker::CumulativeMatchPoints, 0.0),
                rule(Tiebreaker::MatchLoss, 0.0),
                rule(Tiebreaker::OpponentsMatchLoss, 0.0),
                rule(Tiebreaker::OpponentsCumulativeMatchPoints, 0.0),
                rule(Tiebreaker::Random, 0.0),
            ],
        }),
        _ => None,
    }
}

/// How a game scores a Swiss event; a problem when the game is unknown.
pub fn scoring(game: &str) -> GameScoring {
    let scoring = of(game);
    let problems = if scoring.is_none() {
        vec![unknown(game)]
    } else {
        Vec::new()
    };
    GameScoring {
        stamp: Stamp::default(),
        scoring,
        problems,
    }
}

/// The Swiss rounds and top cut a game's tournament rules recommend for a number of
/// players. A limited event that drafts again for its play-off takes 4 rounds and a top 8
/// at 9 to 16 players, where others take 5 rounds and a top 4.
///
/// Neither table plans fewer than 9 players' Swiss with a cut: Flesh and Blood plays 3
/// rounds and no cut up to 8 players, and Magic plays its smallest events as single
/// elimination, so they are planned as the Swiss rounds of that elimination, 2 for up to 4
/// players and 3 for up to 8, with no cut. Past the largest row, Flesh and Blood's 736
/// players, the last row holds.
pub fn recommended_plan(game: &str, players: u32, draft_playoff: bool) -> EventPlan {
    // Each row: the most players it covers, then its rounds and cut.
    let rows: &[(u32, u32, Option<u32>)] = match game {
        "mtg" => &[
            (4, 2, None),
            (8, 3, None),
            (32, 5, Some(8)),
            (64, 6, Some(8)),
            (128, 7, Some(8)),
            (226, 8, Some(8)),
            (409, 9, Some(8)),
            (u32::MAX, 10, Some(8)),
        ],
        "fab" => &[
            (8, 3, None),
            (32, 5, Some(8)),
            (64, 6, Some(8)),
            (128, 7, Some(8)),
            (224, 8, Some(8)),
            (384, 9, Some(8)),
            (u32::MAX, 10, Some(8)),
        ],
        _ => {
            return EventPlan {
                stamp: Stamp::default(),
                rounds: 0,
                cut: None,
                problems: vec![unknown(game)],
            };
        }
    };
    let (rounds, cut) = match players {
        9..=16 if draft_playoff => (4, Some(8)),
        9..=16 => (5, Some(4)),
        _ => rows
            .iter()
            .find(|(most, _, _)| players <= *most)
            .map_or((0, None), |(_, rounds, cut)| (*rounds, *cut)),
    };
    EventPlan {
        stamp: Stamp::default(),
        rounds,
        cut,
        problems: Vec::new(),
    }
}

/// What is wrong with a scoring's numbers, at the path of the scoring given.
pub(crate) fn problems(scoring: &Scoring, path: &str) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (at, rule) in scoring.tiebreakers.iter().enumerate() {
        if !(0.0..=1.0).contains(&rule.floor) {
            let path = format!("{path}/tiebreakers/{at}/floor");
            let params = [("floor", number(rule.floor))];
            problems.push(Problem::new(Code::PairingsFloorInvalid, path, &params));
        }
    }
    problems
}

/// A number as a problem's parameter: as text when it is not finite, since JSON cannot hold it.
pub(crate) fn number(value: f64) -> Value {
    if value.is_finite() {
        Value::Number(value)
    } else {
        Value::Text(value.to_string())
    }
}

fn unknown(game: &str) -> Problem {
    Problem::new(Code::PairingsUnknownGame, "/game", &[("game", game.into())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_has_its_publishers_points() {
        let mtg = scoring("mtg").scoring.unwrap();
        assert_eq!(
            (mtg.win, mtg.draw, mtg.bye, mtg.bye_is_played),
            (3, 1, 3, true)
        );
        let fab = scoring("fab").scoring.unwrap();
        assert_eq!(
            (fab.win, fab.draw, fab.bye, fab.bye_is_played),
            (1, 0, 1, false)
        );
        assert_eq!(
            fab.tiebreakers.last().unwrap().tiebreaker,
            Tiebreaker::Random
        );
        let unknown = scoring("chess");
        assert!(unknown.scoring.is_none());
        assert_eq!(unknown.problems[0].code, "pairings.unknown_game");
    }

    #[test]
    fn plans_follow_each_games_table() {
        let plan = |game, players, draft| {
            let plan = recommended_plan(game, players, draft);
            (plan.rounds, plan.cut)
        };
        assert_eq!(plan("mtg", 4, false), (2, None));
        assert_eq!(plan("mtg", 12, false), (5, Some(4)));
        assert_eq!(plan("mtg", 12, true), (4, Some(8)));
        assert_eq!(plan("mtg", 226, false), (8, Some(8)));
        assert_eq!(plan("mtg", 227, false), (9, Some(8)));
        assert_eq!(plan("mtg", 5000, false), (10, Some(8)));
        assert_eq!(plan("fab", 8, false), (3, None));
        assert_eq!(plan("fab", 224, false), (8, Some(8)));
        assert_eq!(plan("fab", 225, false), (9, Some(8)));
        assert_eq!(plan("fab", 736, false), (10, Some(8)));
        assert_eq!(plan("chess", 10, false), (0, None));
    }
}
