"""Hold the PettingZoo environment to PettingZoo's API, and its games to their seeds."""

import hashlib

import numpy as np
from pettingzoo.test import api_test
from riffle_engine.pettingzoo import RiffleEnv


def test_the_environment_passes_pettingzoos_api_test(duel):
    """Run PettingZoo's API test over a duel of ``player_0`` and ``player_1``."""
    env = RiffleEnv(duel("person"))
    assert env.possible_agents == ["player_0", "player_1"]
    api_test(env, num_cycles=1000)


def played(table, seed):
    """Play a seeded game, each action drawn at random from its mask.

    Args:
        table: The table, as a dict.
        seed: The engine's seed for the game.

    Returns:
        The steps the game took, and the agents left at its end.
    """
    env = RiffleEnv(table)
    env.reset(seed=seed)
    choices = np.random.default_rng(seed)
    steps = []
    for agent in env.agent_iter(100_000):
        observed, reward, terminated, truncated, _ = env.last()
        ended = terminated or truncated
        action = (
            None
            if ended
            else int(choices.choice(np.flatnonzero(observed["action_mask"])))
        )
        seen = hashlib.sha256(observed["observation"].tobytes()).hexdigest()
        steps.append((agent, seen, reward, ended, action))
        env.step(action)
    left = env.agents
    env.close()
    return steps, left


def test_a_seeded_game_of_random_choices_is_the_same_every_time_and_ends(duel):
    """Play one seed twice against a random policy: the same steps, then no agent."""
    steps, left = played(duel("random"), 11)
    assert (steps, left) == played(duel("random"), 11)
    assert steps[-1][3]
    assert left == []
