"""Riffle's rules engine for Python.

The six functions take and give JSON text, as every host language's build does:
``version``, ``coverage``, ``run``, ``reset``, ``step``, and ``record``.
``Environment`` is the learner's environment, a game kept in memory between the
decisions put to the people at its table, and ``Refused`` is the exception it raises
with the engine's problems. ``riffle_engine.pettingzoo`` wraps the environment for
PettingZoo, with the ``pettingzoo`` extra installed.
"""

from riffle_engine._native import (
    SEED_LIMIT,
    Environment,
    Refused,
    coverage,
    record,
    reset,
    run,
    step,
    version,
)

__all__ = [
    "SEED_LIMIT",
    "Environment",
    "Refused",
    "coverage",
    "record",
    "reset",
    "run",
    "step",
    "version",
]
