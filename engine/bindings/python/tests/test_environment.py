"""Hold the learner's environment to the engine's answers and refusals."""

import json

import pytest
import riffle_engine


def test_a_game_is_played_by_the_people_at_its_table_until_it_ends(duel):
    """Answer every decision with the first option allowed, until the game is over."""
    game = riffle_engine.Environment.reset(3, json.dumps(duel("random")))
    assert game.people == [0]
    while (seat := game.agent_selection()) is not None:
        observed = game.observe(seat)
        assert len(observed["observation"]) == game.length
        game.step(observed["action_mask"].index(1))
    observed, reward, terminated, truncated = game.last(0)
    assert len(observed["action_mask"]) == game.actions
    assert reward == game.rewards()[0]
    assert terminated or truncated
    assert game.observe(2) is None


def test_a_refusal_raises_the_problems_the_functions_answer_with(duel):
    """Step with an action no option fills, and read its problem from the exception."""
    game = riffle_engine.Environment.reset(3, json.dumps(duel("random")))
    with pytest.raises(riffle_engine.Refused) as refused:
        game.step(game.actions)
    assert refused.value.problems[0]["code"] == "engine.action_invalid"
    assert refused.value.problems[0]["params"]["action"] == game.actions
    with pytest.raises(riffle_engine.Refused) as refused:
        riffle_engine.Environment.reset(0.5, json.dumps(duel("random")))
    assert refused.value.problems == [
        {"code": "engine.seed_invalid", "params": {"seed": 0.5}}
    ]
