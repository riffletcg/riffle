"""Read one curation file and check its shape: the one place every reader shares.

A shape says what a value must be. A type (``str``, ``int``, ``float``, ``bool``,
``date``, ``dict``) is a value of that type; a tuple is one of the values in it; a
one-item list is a list whose every item is of that kind; and ``Table``, ``Keyed``, and
``Either`` are below. A file that is missing, is not TOML, or is not of its shape is an
error that names the file and says what is wrong with it. Nothing is skipped and nothing
is guessed.
"""

from collections.abc import Mapping
from contextlib import suppress
from dataclasses import dataclass, field
from datetime import date
from pathlib import Path
from typing import Any

from riffle.common import files
from riffle.common.errors import Unreadable

ROOT = Path(__file__).resolve().parents[3] / "curation"

# The versions of a file's shape this code reads.
VERSION = (1,)

_NAMES = {
    str: "text",
    int: "a whole number",
    float: "a number",
    bool: "true or false",
    date: "a date",
    dict: "a table",
    list: "a list",
}


@dataclass(frozen=True)
class Table:
    """The keys a table must have and may have, each with the kind of its value.

    An open table may hold other keys too, which are not checked.
    """

    required: Mapping[str, Any]
    optional: Mapping[str, Any] = field(default_factory=dict)
    open: bool = False


@dataclass(frozen=True)
class Keyed:
    """A table of entries by name, every entry of one kind."""

    each: Any


@dataclass(frozen=True)
class Either:
    """A value of any one of several kinds."""

    kinds: tuple[Any, ...]


def _typed(path: Path, value: Any, kind: type, at: str) -> None:
    # A whole number is a number; true is not a whole number, and a time is not a date.
    accepted = (int, float) if kind is float else (kind,)
    if type(value) not in accepted:
        raise Unreadable(
            path, f"{at or 'the file'} should be {_NAMES[kind]}, and is {value!r}"
        )


def _under(at: str, key: str) -> str:
    return f"{at}.{key}" if at else key


def check(path: Path, value: Any, kind: Any, at: str = "") -> None:
    """Refuse a value that is not of its kind, saying where in the file it is.

    Raises:
        Unreadable: The value, or something inside it, is not what the kind says.
    """
    if isinstance(kind, tuple):
        if not any(type(value) is type(choice) and value == choice for choice in kind):
            raise Unreadable(
                path, f"{at} is {value!r}, not {' or '.join(map(repr, kind))}"
            )
    elif isinstance(kind, Either):
        for option in kind.kinds:
            with suppress(Unreadable):
                check(path, value, option, at)
                return
        raise Unreadable(
            path, f"{at} is {value!r}, which is none of the kinds it may be"
        )
    elif isinstance(kind, list):
        _typed(path, value, list, at)
        for n, item in enumerate(value):
            check(path, item, kind[0], f"{at}[{n}]")
    elif isinstance(kind, Keyed):
        _typed(path, value, dict, at)
        for key, entry in value.items():
            check(path, entry, kind.each, _under(at, key))
    elif isinstance(kind, Table):
        _table(path, value, kind, at)
    else:
        _typed(path, value, kind, at)


def _table(path: Path, value: Any, kind: Table, at: str) -> None:
    """Refuse a table with a missing key, a key not allowed, or a mistyped value."""
    _typed(path, value, dict, at)
    for key in kind.required:
        if key not in value:
            raise Unreadable(path, f"{_under(at, key)} is missing")
    known = {**kind.required, **kind.optional}
    for key, item in value.items():
        if key in known:
            check(path, item, known[key], _under(at, key))
        elif not kind.open:
            raise Unreadable(path, f"{_under(at, key)} is not a key this file may have")


def read(path: Path, shape: Table, required: bool = True) -> dict[str, Any]:
    """Read one file and return its table, checked against its shape.

    A file that is not required and is not there is an empty table.

    Raises:
        Unreadable: The file is missing, cannot be read as TOML, or is not of its shape.
    """
    table = files.read_toml(path)
    if table is None:
        if required:
            raise Unreadable(path, "is missing")
        return {}
    check(path, table, shape)
    return table


def each(
    where: Path, shape: Table, name: str | None = None
) -> dict[str, dict[str, Any]]:
    """Read every file of a folder, keyed by its stem; none when there is no folder.

    Raises:
        Unreadable: A file is not of its shape, or the name it gives itself under the
            key ``name`` is not the name of its file.
    """
    found = {}
    for path in sorted(where.glob("*.toml")):
        table = read(path, shape)
        if name is not None and table[name] != path.stem:
            raise Unreadable(
                path,
                f"{name} is {table[name]!r}, and the file is named for {path.stem!r}",
            )
        found[path.stem] = table
    return found


def folder(root: Path | None) -> Path:
    """Return the curation folder in use: the one given, else the checkout's own.

    Raises:
        Unreadable: There is no such folder.
    """
    found = ROOT if root is None else root
    if not found.is_dir():
        raise Unreadable(found, "the curation folder is missing")
    return found


def rest(table: Mapping[str, Any]) -> dict[str, Any]:
    """Return a file's table without the key that only says its version."""
    return {key: value for key, value in table.items() if key != "version"}
