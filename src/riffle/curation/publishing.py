"""What a build must pass before its tables move on, and how each dataset is described.

A quality gate is one check on a build, with a level: a gate at ``warn`` is reported,
and a gate at ``hold`` keeps its dataset on the last build that passed. A published cell
built from rows people chose to share needs enough distinct contributors, none of them
holding too large a share of it.
"""

from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from riffle.curation.reading import VERSION, Keyed, Table, each, folder, read, rest

DIMENSIONS = (
    "completeness",
    "uniqueness",
    "validity",
    "consistency",
    "accuracy",
    "timeliness",
)

_GATE = Table(
    required={"dimension": DIMENSIONS, "level": ("warn", "hold")},
    optional={"threshold": float},
)
_KNOWN = Table(
    required={"game": str, "name": str, "set": str}, optional={"number": str}
)
_QUALITY = Table(
    required={
        "version": VERSION,
        "gates": Keyed(_GATE),
        "cells": Table(required={"min_contributors": int, "max_share": float}),
    },
    optional={"known": [_KNOWN]},
)
_DATASET = Table(
    required={
        "version": VERSION,
        "title": str,
        "summary": str,
        "creators": [dict],
        "keywords": [str],
        "licence": str,
        "cadence": str,
        "contact": str,
    },
    optional={"caveats": [str]},
)


@dataclass(frozen=True)
class Gate:
    """One check on a build: what it measures, what failing it does, and any limit."""

    name: str
    dimension: str
    level: str
    threshold: float | None = None


@dataclass(frozen=True)
class Known:
    """One item a build must hold as written: name, set code, and number where given."""

    game: str
    name: str
    set: str
    number: str | None = None


CONSENTED = "consented"
"""The basis of a row built from data people chose to share."""


@dataclass(frozen=True)
class Quality:
    """The quality gates by name, and the items a build must hold.

    It also holds the limits on a published cell.
    """

    gates: Mapping[str, Gate]
    min_contributors: int
    max_share: float
    known: tuple[Known, ...] = ()

    def publishable(
        self, basis: str, contributors: int, top_share: float, before: int | None = None
    ) -> bool:
        """Say whether a cell may be published.

        A cell built from consented data needs enough contributors, none holding too
        large a share of it, and, where it was published before, a change in its
        contributors of none or of enough of them, so no one person's rows can be told
        from the difference. Any other cell may be published.

        Args:
            basis: What the cell's rows were built from.
            contributors: How many people's rows the cell holds.
            top_share: The share of the cell the largest contributor holds.
            before: How many contributors the cell had when it was last published; none
                if never.
        """
        if basis != CONSENTED:
            return True
        grown = 0 if before is None else abs(contributors - before)
        return (
            contributors >= self.min_contributors
            and top_share <= self.max_share
            and not 0 < grown < self.min_contributors
        )


def quality(root: Path | None = None) -> Quality:
    """Return the quality gates and the limits on a published cell."""
    table = read(folder(root) / "quality.toml", _QUALITY)
    return Quality(
        gates={name: Gate(name=name, **gate) for name, gate in table["gates"].items()},
        known=tuple(Known(**known) for known in table.get("known", ())),
        **table["cells"],
    )


def datasets(root: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return each dataset's one description; none when no dataset has a file."""
    found = each(folder(root) / "datasets", _DATASET)
    return {dataset: rest(table) for dataset, table in found.items()}
