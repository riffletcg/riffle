"""The search dataset as the core's search reads it on a device: one row a printing.

The core joins the three tables into the rows a search reads, as every device does, so a
search gives the same answer here as anywhere.
"""

from pathlib import Path
from typing import Any

import riffle_core

from riffle.build import driver

DATASET = "search"
ITEMS = "search_items"
PRINTINGS = "search_printings"
NAMES = "search_names"


def _plain(value: Any) -> Any:
    """Return a value as the core reads a column: a map as a record, a date as a day."""
    if isinstance(value, list) and all(isinstance(each, tuple) for each in value):
        return dict(value)
    if hasattr(value, "isoformat"):
        return value.isoformat()
    return value


def _table(build_id: str, table: str, root: Path | None) -> list[riffle_core.TableRow]:
    return [
        riffle_core.TableRow(
            {
                column: _plain(value)
                for column, value in row.items()
                if value is not None
            }
        )
        for row in driver.rows(build_id, DATASET, table, root=root)
    ]


def dataset(
    build_id: str, game: str, *, root: Path | None = None
) -> riffle_core.SearchDataset:
    """Return a game's search dataset of a build, joined by the core."""
    return riffle_core.search_dataset(
        game,
        None,
        _table(build_id, ITEMS, root),
        _table(build_id, PRINTINGS, root),
        _table(build_id, NAMES, root),
    )
