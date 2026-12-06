"""The search dataset as the core's search reads it on a device: one row a printing.

The core joins the three tables into the rows a search reads, as every device does, so a
search gives the same answer here as anywhere. ``size`` says how many bytes the dataset's
files take, which is what a device downloads.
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
    """Return a value as the core reads a column: a map as a record, a date as its day."""
    if isinstance(value, list) and all(isinstance(each, tuple) for each in value):
        return dict(value)
    if hasattr(value, "isoformat"):
        return value.isoformat()
    return value


def _table(build_id: str, table: str, root: Path | None) -> list[riffle_core.TableRow]:
    return [
        riffle_core.TableRow({column: _plain(value) for column, value in row.items() if value is not None})
        for row in driver.read(build_id, DATASET, table, root=root).to_pylist()
    ]


def dataset(build_id: str, game: str, *, root: Path | None = None) -> riffle_core.SearchDataset:
    """Return a game's search dataset of a build, joined by the core."""
    return riffle_core.search_dataset(
        game,
        None,
        _table(build_id, ITEMS, root),
        _table(build_id, PRINTINGS, root),
        _table(build_id, NAMES, root),
    )


def rows(build_id: str, game: str, *, root: Path | None = None) -> list[riffle_core.Row]:
    """Return a game's printings of a build's search dataset as rows the core's search reads."""
    return dataset(build_id, game, root=root).rows


def items(build_id: str, game: str, *, root: Path | None = None) -> dict[str, str]:
    """Return the item each of a game's printings is a printing of, by the printing."""
    return {each.product_id: each.item_id for each in dataset(build_id, game, root=root).products}


def size(build_id: str, *, root: Path | None = None) -> dict[str, int]:
    """Return the bytes of each of the search dataset's files in a build, which a device downloads."""
    return {
        table: driver.where(build_id, DATASET, table, root=root).stat().st_size
        for table in (ITEMS, PRINTINGS, NAMES)
    }
