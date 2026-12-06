"""What the commands under ``captures`` and ``build`` share: the command line's contract.

A command exits 0 when it did its work, 1 when the work failed, 2 when it was asked wrongly,
and 3 when it ran and a check found something, so a script can tell wrong from broken. A
command that reads takes ``--json`` and then prints one JSON document and nothing else.
``--data-dir`` names the data directory in place of ``$RIFFLE_DATA``.
"""

import json
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import asdict, is_dataclass
from datetime import datetime
from enum import Enum
from pathlib import Path
from typing import Annotated, Any

import typer

from riffle.cli._common import _echo
from riffle.common import times
from riffle.common.errors import RiffleError

FAILED = 1
FOUND = 3

DataDir = Annotated[
    Path | None,
    typer.Option("--data-dir", help="The data directory, in place of $RIFFLE_DATA.", file_okay=False),
]
Json = Annotated[bool, typer.Option("--json", help="Print one JSON document and nothing else.")]


def _plain(value: object) -> Any:
    """Turn what JSON has no form for into what it has: a time as it is kept on disk, a path as text."""
    if isinstance(value, datetime):
        return times.stamp(value)
    if isinstance(value, Enum):
        return value.value
    if is_dataclass(value) and not isinstance(value, type):
        return asdict(value)
    return str(value)


def document(value: object) -> None:
    """Print one JSON document."""
    _echo(json.dumps(value, default=_plain, ensure_ascii=False, indent=1))


@contextmanager
def failing() -> Iterator[None]:
    """Exit 1 with the reason on standard error when the work in the block fails."""
    try:
        yield
    except RiffleError as e:
        _echo(str(e), err=True)
        raise typer.Exit(FAILED) from e


def when(text: str | None) -> datetime | None:
    """Read a time or a day a person typed; a day is its first moment in UTC."""
    if text is None:
        return None
    try:
        return times.parse(text if "T" in text else f"{text}T00:00:00Z")
    except ValueError as e:
        raise typer.BadParameter(f"{text} is not a day (2026-12-02) or a time with its zone") from e
