"""Riffle's games as a PettingZoo environment, a learner playing a person's seats.

The environment follows PettingZoo's agent-environment cycle
(https://pettingzoo.farama.org/api/aec/) over the engine's ``Environment``, which keeps
the game in memory between decisions. It needs the package's ``pettingzoo`` extra.
"""

import json
from typing import ClassVar

import gymnasium
import numpy as np
from gymnasium.spaces import Box, Dict, Discrete
from pettingzoo import AECEnv

from riffle_engine._native import SEED_LIMIT, Environment


class RiffleEnv(AECEnv):
    """A game of one of the engine's games, each seat a person plays an agent.

    The table is the one the engine's ``reset`` takes: its seats, their decks and who
    plays each, the behaviours of every item, and the turns a game lasts at most. The
    seats a policy plays answer on their own; each seat a person plays is an agent named
    ``player_<n>`` by its place at the table. An agent observes the game in its game's
    encoding (``engine/contracts/observation``) as a dict of ``observation`` and
    ``action_mask``, and acts by the place of an option in the decision put to it, which
    its mask must allow. A seat's game ends when the seat loses or the game is over, and
    is truncated when the game stops at its last turn with the seat in it. Its reward at
    a step is the change since its last, so its rewards add up to 1 for a win, -1 for a
    loss, and 0 otherwise.

    Args:
        table: The table, as a dict.
        render_mode: Always None: the environment draws nothing.

    Raises:
        Refused: The engine refused the table, with its problems.
        ValueError: A render mode was asked for, or no seat is a person's.
    """

    metadata: ClassVar[dict] = {
        "name": "riffle_v0",
        "render_modes": [],
        "is_parallelizable": False,
    }

    def __init__(self, table, render_mode=None):
        super().__init__()
        if render_mode is not None:
            raise ValueError(f"render_mode must be None, not {render_mode!r}")
        self.render_mode = render_mode
        self._setup = json.dumps(table)
        # A game dealt now checks the table and says which seats are people's and the
        # encoding's sizes.
        self._game = Environment.reset(0, self._setup)
        if not self._game.people:
            raise ValueError(
                "the table has no seat a person plays, so the environment has no agents"
            )
        self._seats = {f"player_{seat}": seat for seat in self._game.people}
        self._agents = {seat: agent for agent, seat in self._seats.items()}
        self.possible_agents = list(self._seats)
        int32 = np.iinfo(np.int32)
        observation = Box(int32.min, int32.max, (self._game.length,), np.int32)
        action_mask = Box(0, 1, (self._game.actions,), np.int8)
        self._observation_space = Dict(observation=observation, action_mask=action_mask)
        self._action_space = Discrete(self._game.actions)
        self.observation_spaces = dict.fromkeys(
            self.possible_agents, self._observation_space
        )
        self.action_spaces = dict.fromkeys(self.possible_agents, self._action_space)
        self._seeds = np.random.default_rng()

    def observation_space(self, agent):
        """Give the space of an agent's observations, the same for every agent."""
        return self._observation_space

    def action_space(self, agent):
        """Give the space of an agent's actions, the same for every agent."""
        return self._action_space

    def reset(self, seed=None, options=None):
        """Deal a new game and play it until a person must decide.

        Args:
            seed: The engine's seed for the game, a whole number below ``SEED_LIMIT``.
                With none, the seed is drawn from the seeds that follow the last seed
                given.
            options: Not read.
        """
        if seed is not None:
            self._seeds = np.random.default_rng(seed)
        dealt = int(self._seeds.integers(SEED_LIMIT)) if seed is None else seed
        self._game = Environment.reset(dealt, self._setup)
        self.agents = self.possible_agents[:]
        self.rewards = dict.fromkeys(self.agents, 0)
        self._cumulative_rewards = dict.fromkeys(self.agents, 0)
        self.terminations = dict.fromkeys(self.agents, False)
        self.truncations = dict.fromkeys(self.agents, False)
        self.infos = {agent: {} for agent in self.agents}
        self._totals = self._game.rewards()
        self.agent_selection = self.agents[0]
        self._update()

    def observe(self, agent):
        """Give an agent's observation and its action mask, as NumPy arrays."""
        observed = self._game.observe(self._seats[agent])
        return {
            "observation": np.asarray(observed["observation"], dtype=np.int32),
            "action_mask": np.asarray(observed["action_mask"], dtype=np.int8),
        }

    def step(self, action):
        """Answer the selected agent's decision, or retire the agent after its game."""
        agent = self.agent_selection
        if self.terminations[agent] or self.truncations[agent]:
            self._was_dead_step(action)
        else:
            self._cumulative_rewards[agent] = 0
            self._game.step(int(action))
            self._update()

    def _update(self):
        """Give each agent its reward, end the games that ended, and select who acts."""
        totals = self._game.rewards()
        asked = self._game.agent_selection()
        self.rewards = {
            agent: totals[seat] - self._totals[seat]
            for agent, seat in self._seats.items()
            if agent in self.agents
        }
        # A seat's game ends only when the game does or the seat loses, which changes
        # its reward.
        if asked is None or totals != self._totals:
            for agent in self.agents:
                _, _, self.terminations[agent], self.truncations[agent] = (
                    self._game.last(self._seats[agent])
                )
        self._totals = totals
        self._accumulate_rewards()
        if asked is not None:
            self.agent_selection = self._agents[asked]
        self._deads_step_first()

    def render(self):
        """Draw nothing: the environment has no render mode."""
        gymnasium.logger.warn(
            "RiffleEnv has no render mode, so render() draws nothing."
        )

    def close(self):
        """Stop the game, and its thread with it."""
        self._game = None
