//! Every Magic scenario in the behaviours release passes, and every behaviour's status is
//! true.

use riffle_engine_mtg::GAME;
use riffle_engine_mtg::scenario::Magic;
use riffle_engine_testing::scenarios::{check, spoilt};

#[test]
fn every_scenario_passes_and_every_status_is_true() {
    check::<Magic>(GAME);
}

#[test]
fn a_scenario_that_expects_the_wrong_state_fails() {
    let problems = spoilt::<Magic>(GAME, "two-damage-doublers", "8\n", "14\n");
    let wrong = "step 3: expected the life totals to be [20, 14]; it is [20, 8]";
    assert_eq!(problems, [wrong]);
}
