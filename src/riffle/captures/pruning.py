"""Deleting the readings a newer whole reading replaces, for the one source allowed it.

The store keeps everything as it came, and nothing kept is deleted, with one exception:
the service's consented feeds. A person who stops sharing drops out of the service's
feed, and the platform must then stop holding their rows too, so once a run has kept a
whole reading of a consented feed, every older capture of it goes. Only a source named
in ``PRUNABLE`` ever has anything deleted, and the writer refuses any other.

This module rewrites a record file without the records named; the writer decides what
goes, under the source's lock.
"""

from collections.abc import Collection
from pathlib import Path

from riffle.captures import records
from riffle.common import files
from riffle.common.errors import RiffleError

PRUNABLE = frozenset({"consented"})
"""The sources whose captures are deleted once a newer whole reading replaces them."""


class NotPrunable(RiffleError):
    """A source's captures were to be deleted, and its captures are kept for good."""


def within(feed: str, name: str) -> bool:
    """Say whether a feed is a paged feed's first page or one of its further pages."""
    return name == feed or name.startswith(f"{feed}/")


def rewrite(path: Path, gone: Collection[str]) -> bool:
    """Write a record file again without the records named and the requests for them.

    A file left with no record is deleted. Every other record is copied as it is.

    Returns:
        Whether the file changed.
    """
    seen = list(records.scan(path))
    dropped = set()
    for number, record in enumerate(seen):
        if record.record in gone:
            dropped.add(number)
            # The request that asked for an answer is the record just before it.
            if number and seen[number - 1].kind == records.REQUEST:
                dropped.add(number - 1)
    kept = [record for number, record in enumerate(seen) if number not in dropped]
    if dropped and not kept:
        path.unlink()
    elif dropped:
        with (
            path.open("rb") as old,
            files.replacing(path) as part,
            part.open("wb") as new,
        ):
            for record in kept:
                old.seek(record.offset)
                new.write(old.read(record.length))
    return bool(dropped)
