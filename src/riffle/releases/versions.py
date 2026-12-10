"""A release's version, and how a change of schema moves it.

A version is ``MAJOR.YYYYMMDD.N``: the dataset's stability promise, the UTC date of the
build it was made from, and the count of the dataset's releases that day, from 0. It is
a valid semantic version and sorts in the order the releases were made.

The major is chosen by the compatibility rules and never by hand. While it is 0,
anything may change at any time, as semantic versioning says of major version zero, so
it stays 0 until the schema is declared stable. From 1 on, a breaking change to any
table raises it by one. A change to a table is additive when it only adds a column a
reader may ignore (one that may be empty); it is breaking when it removes, renames, or
retypes a column, adds one that must always have a value, or changes the table's key.
"""

import re
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from datetime import date
from typing import Any

from riffle.common.errors import RiffleError

FORM = re.compile(r"(0|[1-9]\d*)\.(20\d{6})\.(0|[1-9]\d*)")
NONE = "none"
ADDITIVE = "additive"
BREAKING = "breaking"


@dataclass(frozen=True, order=True)
class Version:
    """A release's version, ordered as the releases were made."""

    major: int
    day: str
    """The build's UTC date as YYYYMMDD."""
    count: int

    def __str__(self) -> str:
        """Write the version as MAJOR.YYYYMMDD.N."""
        return f"{self.major}.{self.day}.{self.count}"


def parse(text: str) -> Version:
    """Read a version.

    Raises:
        RiffleError: The text is not of the form MAJOR.YYYYMMDD.N.
    """
    found = FORM.fullmatch(text)
    if found is None:
        raise RiffleError(f"{text} is not a release version (MAJOR.YYYYMMDD.N)")
    return Version(int(found[1]), found[2], int(found[3]))


def chosen(
    day: date, before: Version | None, taken: Iterable[Version], breaking: bool
) -> Version:
    """Choose the version of a new release.

    Args:
        day: The UTC date of the build the release is made from.
        before: The newest release of the dataset in the same channel, if there is one.
        taken: Every version of the dataset already staged, in any channel, discarded
            ones included.
        breaking: Whether any table changed in a way that breaks a reader.

    Raises:
        RiffleError: The build is older than the release before it.
    """
    stamp = f"{day:%Y%m%d}"
    if before is not None and stamp < before.day:
        raise RiffleError(
            f"the build is of {stamp}, older than the release before it, {before}"
        )
    major = 0 if before is None else before.major + (breaking and before.major > 0)
    return Version(major, stamp, sum(1 for each in taken if each.day == stamp))


def _fields(document: Mapping[str, Any]) -> dict[str, Mapping[str, Any]]:
    return {field["name"]: field for field in document["fields"]}


def _metadata(document: Mapping[str, Any], key: str) -> str | None:
    return next(
        (each["value"] for each in document.get("metadata", ()) if each["key"] == key),
        None,
    )


def changes(
    before: Mapping[str, Any], after: Mapping[str, Any]
) -> tuple[str, list[str]]:
    """Class the change from one Arrow schema document to another, and say what changed.

    Returns:
        The class, ``none``, ``additive``, or ``breaking``, and one sentence per change.
    """
    old, new = _fields(before), _fields(after)
    said: list[str] = []
    breaking = False
    for name in sorted(old.keys() - new.keys()):
        said.append(f"column {name} removed")
        breaking = True
    for name in sorted(new.keys() - old.keys()):
        required = not new[name].get("nullable", True)
        said.append(f"column {name} added{', always with a value' if required else ''}")
        breaking |= required
    for name in sorted(old.keys() & new.keys()):
        if old[name]["type"] != new[name]["type"] or old[name].get("children") != new[
            name
        ].get("children"):
            said.append(f"column {name} changed type")
            breaking = True
        elif old[name].get("nullable", True) and not new[name].get("nullable", True):
            said.append(f"column {name} now always has a value")
    if _metadata(before, "key") != _metadata(after, "key"):
        said.append(
            f"key changed from {_metadata(before, 'key')} to {_metadata(after, 'key')}"
        )
        breaking = True
    return (BREAKING if breaking else ADDITIVE if said else NONE), said
