//! Every Flesh and Blood scenario in the behaviours release passes, and every behaviour's
//! status is true.

use riffle_engine_fab::GAME;
use riffle_engine_fab::scenario::FleshAndBlood;
use riffle_engine_testing::scenarios::{check, spoilt};

#[test]
fn every_scenario_passes_and_every_status_is_true() {
    check::<FleshAndBlood>(GAME);
}

#[test]
fn a_scenario_that_expects_the_wrong_state_fails() {
    let problems = spoilt::<FleshAndBlood>(GAME, "fab-dominate", "37\n", "36\n");
    let wrong = "step 8: expected the life totals to be [40, 36]; it is [40, 37]";
    assert_eq!(problems, [wrong]);
}
