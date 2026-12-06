"""What a person decides against a source: a renamed id, a wrong row, and a wrong capture.

An alias maps an id a source renamed to the id the row was first derived from, so the row
keeps its Riffle id. A merge maps a row a source folded into another to the row that is
kept. A correction overrides one row, last of all. An exclusion sets one
capture aside for the build; the capture itself stays in the store. Corrections and
exclusions each carry a reason and a date.
"""

import re
from dataclasses import dataclass
from datetime import date
from pathlib import Path
from typing import Any

from riffle.common.errors import Unreadable
from riffle.curation.reading import VERSION, Keyed, Table, folder, read

_ALIASES = Table(required={"version": VERSION}, optional={"aliases": Keyed(str), "merges": Keyed(str)})
_CORRECTION = Table(required={"reason": str, "date": date}, open=True)
_CORRECTIONS = Table(required={"version": VERSION}, optional={"corrections": [_CORRECTION]})
_EXCLUSION = Table(required={"feed": str, "stamp": str, "sha256": str, "reason": str, "date": date})
_EXCLUSIONS = Table(required={"version": VERSION}, optional={"exclusions": [_EXCLUSION]})
_SHA256 = re.compile(r"[0-9a-f]{64}")


@dataclass(frozen=True)
class Exclusion:
    """One capture the build sets aside, by its identity, and why and when it was set aside."""

    source: str
    feed: str
    stamp: str
    sha256: str
    reason: str
    date: date


def aliases(source: str, root: Path | None = None) -> dict[str, str]:
    """Return one identifier scheme's renamed ids, each with the id its row was first derived from.

    The scheme is the seed prefix, such as ``scryfall_oracle``; none when it has no file.

    Raises:
        Unreadable: An alias points at another alias instead of at the first id.
    """
    path = folder(root) / "aliases" / f"{source}.toml"
    found: dict[str, str] = read(path, _ALIASES, required=False).get("aliases", {})
    chained = sorted(renamed for renamed, first in found.items() if first in found)
    if chained:
        raise Unreadable(path, f"{', '.join(chained)} point at other aliases; point them at the first id")
    return found


def merges(source: str, root: Path | None = None) -> dict[str, str]:
    """Return one identifier scheme's merged ids, each with the id of the row that stands for it now.

    A source that folds two of its rows into one says so nowhere a build can read, so a
    person records it beside the scheme's aliases; none when the scheme has no file.

    Raises:
        Unreadable: A merged id points at an id that was merged away itself.
    """
    path = folder(root) / "aliases" / f"{source}.toml"
    found: dict[str, str] = read(path, _ALIASES, required=False).get("merges", {})
    chained = sorted(retired for retired, survivor in found.items() if survivor in found)
    if chained:
        raise Unreadable(
            path, f"{', '.join(chained)} point at merged ids; point them at the row that is kept"
        )
    return found


def corrections(table: str, root: Path | None = None) -> tuple[dict[str, Any], ...]:
    """Return the row-level overrides of one table, in file order; none when it has no file."""
    found = read(folder(root) / "corrections" / f"{table}.toml", _CORRECTIONS, required=False)
    return tuple(found.get("corrections", ()))


def exclusions(source: str, root: Path | None = None) -> tuple[Exclusion, ...]:
    """Return the captures of one source that the build sets aside; none when it has no file.

    Raises:
        Unreadable: An exclusion's digest is not a SHA-256 in lower-case hexadecimal.
    """
    path = folder(root) / "exclusions" / f"{source}.toml"
    found = tuple(
        Exclusion(source=source, **row)
        for row in read(path, _EXCLUSIONS, required=False).get("exclusions", ())
    )
    for n, exclusion in enumerate(found):
        if not _SHA256.fullmatch(exclusion.sha256):
            raise Unreadable(path, f"exclusions[{n}].sha256 is not a SHA-256 digest: {exclusion.sha256!r}")
    return found
