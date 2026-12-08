//! Each player's chance of making the cut: counted exactly for small events, checked by hand,
//! and estimated for larger ones, where the runs are the same for a seed and add up to the cut.

use proptest::prelude::*;
use riffle_core_api::{
    CutMethod, CutOdds, MatchRates, PlayedTable, Projection, Scoring, Tiebreaker, TiebreakerRule,
};
use riffle_core_pairings::cut_odds;

fn won(first: &str, second: &str) -> PlayedTable {
    PlayedTable {
        first: Some(first.to_owned()),
        second: Some(second.to_owned()),
        first_wins: Some(2),
        second_wins: Some(0),
        drawn_games: 0,
    }
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|at| format!("p{at:02}")).collect()
}

fn projection(rounds: u32, cut: u32) -> Projection {
    Projection {
        scoring: Scoring {
            win: 3,
            draw: 1,
            bye: 3,
            bye_is_played: true,
            tiebreakers: Vec::new(),
        },
        rounds,
        cut,
        rates: None,
        player: None,
        runs: 400,
        seed: 7,
    }
}

fn chance(odds: &CutOdds, player: &str) -> f64 {
    let found = odds.players.iter().find(|each| each.player == player);
    found.expect("the player has a chance").cut.chance
}

/// Six players before the last round: a and b on six points, d and e on three, c and f on
/// none. The round pairs a with b, d with e, and c with f, and two make the cut.
fn six() -> (Vec<String>, Vec<PlayedTable>) {
    let players = ["a", "b", "c", "d", "e", "f"].map(str::to_owned).to_vec();
    let tables = vec![
        won("a", "c"),
        won("b", "d"),
        won("e", "f"),
        won("a", "e"),
        won("b", "c"),
        won("d", "f"),
    ];
    (players, tables)
}

#[test]
fn a_draw_between_the_two_leaders_puts_both_in_the_cut() {
    let (players, tables) = six();
    let odds = cut_odds(
        &players,
        &tables,
        &Projection {
            player: Some("b".to_owned()),
            ..projection(1, 2)
        },
    );
    assert_eq!(odds.method, CutMethod::Exact);
    let order: Vec<&str> = odds
        .players
        .iter()
        .map(|each| each.player.as_str())
        .collect();
    assert_eq!(order, ["a", "b", "d", "e", "c", "f"]);
    // The loser of a and b ends on six points, level with the winner of d and e.
    assert_eq!(chance(&odds, "a"), 0.75);
    assert_eq!(chance(&odds, "d"), 0.25);
    assert_eq!(chance(&odds, "c"), 0.0);
    let this_round = odds.this_round.expect("b plays a");
    assert_eq!(this_round.opponent, "a");
    let after = [this_round.win, this_round.draw, this_round.loss].map(|each| each.chance);
    assert_eq!(after, [1.0, 1.0, 0.5]);
}

#[test]
fn the_round_in_progress_is_played_out_as_paired() {
    let (players, mut tables) = six();
    // The last round is paired against the crate's rule: a with d, b with e, c with f.
    for (first, second) in [("a", "d"), ("b", "e"), ("c", "f")] {
        tables.push(PlayedTable {
            first_wins: None,
            second_wins: None,
            ..won(first, second)
        });
    }
    let odds = cut_odds(&players, &tables, &projection(1, 2));
    // a and b each lose to a player who then has six points, half the time.
    assert_eq!(chance(&odds, "a"), 0.75);
    assert_eq!(chance(&odds, "d"), 0.25);
}

#[test]
fn opponents_match_wins_part_players_on_equal_points() {
    // c and d have three points each. c met d (one win in two) and a (two in two), for 0.75;
    // d met c (0.5) and b (none, raised to the floor of 0.33), for 0.415.
    let players = ["a", "b", "c", "d"].map(str::to_owned);
    let tables = [won("a", "b"), won("c", "d"), won("a", "c"), won("d", "b")];
    let level = cut_odds(&players, &tables, &projection(0, 2));
    assert_eq!([chance(&level, "c"), chance(&level, "d")], [0.5, 0.5]);
    let scoring = Scoring {
        tiebreakers: vec![TiebreakerRule {
            tiebreaker: Tiebreaker::OpponentsMatchWin,
            floor: 0.33,
        }],
        ..projection(0, 2).scoring
    };
    let parted = Projection {
        scoring,
        ..projection(0, 2)
    };
    let odds = cut_odds(&players, &tables, &parted);
    assert_eq!([chance(&odds, "c"), chance(&odds, "d")], [1.0, 0.0]);
}

#[test]
fn chances_of_each_result_are_read_from_the_first_player() {
    let players = ["a", "b"].map(str::to_owned);
    let rates = MatchRates {
        win: 0.6,
        draw: 0.1,
        loss: 0.3,
    };
    let odds = cut_odds(
        &players,
        &[],
        &Projection {
            rates: Some(rates),
            ..projection(1, 1)
        },
    );
    // a is first at the table; a draw leaves them level, each with half the place.
    assert_eq!(chance(&odds, "a"), 0.6 + 0.1 * 0.5);
    assert_eq!(chance(&odds, "b"), 0.3 + 0.1 * 0.5);
}

#[test]
fn a_large_event_is_estimated_and_the_same_for_a_seed() {
    // Eleven matches are too many to count, and half the players win theirs.
    let players = names(22);
    let odds = cut_odds(&players, &[], &projection(1, 11));
    assert_eq!(odds.method, CutMethod::MonteCarlo);
    for each in &odds.players {
        let error = each.cut.error.expect("an estimate has an error");
        assert!((each.cut.chance - 0.5).abs() < 5.0 * error, "{each:?}");
    }
    assert_eq!(odds, cut_odds(&players, &[], &projection(1, 11)));
}

#[test]
fn numbers_that_cannot_be_used_are_problems() {
    let players = names(22);
    let rates = MatchRates {
        win: 0.5,
        draw: 0.5,
        loss: 0.5,
    };
    let odds = cut_odds(
        &players,
        &[],
        &Projection {
            rates: Some(rates),
            runs: 1,
            ..projection(1, 8)
        },
    );
    let codes: Vec<&str> = odds
        .problems
        .iter()
        .map(|each| each.code.as_str())
        .collect();
    assert_eq!(codes, ["pairings.rates_invalid", "pairings.runs_needed"]);
    assert!(odds.players.is_empty());
}

prop_compose! {
    fn event()(count in 1_usize..=12)(
        count in Just(count),
        tables in prop::collection::vec((0..count, 0..count), 0..12),
        rounds in 0_u32..=3,
        cut in 0_u32..=8,
        draw in 0_u32..=2,
    ) -> (Vec<String>, Vec<PlayedTable>, Projection) {
        let players = names(count);
        let tables = tables
            .into_iter()
            .filter(|(one, other)| one != other)
            .map(|(one, other)| won(&players[one], &players[other]))
            .collect();
        let draw = f64::from(draw) / 4.0;
        let rates = MatchRates { win: (1.0 - draw) / 2.0, draw, loss: (1.0 - draw) / 2.0 };
        let projection = Projection {
            rates: Some(rates),
            runs: 20,
            ..projection(rounds, cut)
        };
        (players, tables, projection)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn the_chances_add_up_to_the_places_in_the_cut((players, tables, projection) in event()) {
        let odds = cut_odds(&players, &tables, &projection);
        let total: f64 = odds.players.iter().map(|each| each.cut.chance).sum();
        let places = players.len().min(projection.cut as usize) as f64;
        prop_assert!((total - places).abs() < 1e-9, "{total} for {places}");
        prop_assert!(odds.players.iter().all(|each| (0.0..=1.0).contains(&each.cut.chance)));
    }
}
