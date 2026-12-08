"""Choose the captures a build reads, by their identity.

A capture is named by its source, feed, stamp, and SHA-256, wherever the store is moved.
A build reads every capture of the feeds its staging models cover, since the history
tables are built from every capture in order, without the captures curation sets aside.
The manifest lists them by identity, and ``named`` finds the same captures again from
that list.
"""

from collections.abc import Iterable, Mapping, Sequence
from datetime import datetime
from pathlib import Path
from typing import Any

import riffle.curation as curation
from riffle.build.project import Feed
from riffle.captures import Capture, reading
from riffle.common import times
from riffle.common.errors import RiffleError


class NoInput(RiffleError):
    """The store has no capture the build can read, or not the ones asked for."""


def _ordered(captures: Iterable[Capture]) -> tuple[Capture, ...]:
    """Return captures one to an identity, in an order that depends only on identity."""
    held = {capture.identity: capture for capture in captures}
    return tuple(held[identity] for identity in sorted(held))


def written(capture: Capture) -> dict[str, str]:
    """Return a capture's identity as a manifest holds it."""
    return {
        "source": capture.source,
        "feed": capture.feed,
        "stamp": times.stamp(capture.stamp),
        "sha256": capture.sha256,
    }


def chosen(
    feeds: Sequence[Feed],
    *,
    until: datetime | None = None,
    root: Path | None = None,
    curated: Path | None = None,
) -> tuple[Capture, ...]:
    """Return the captures a build reads: all a staging model covers and curation keeps.

    Args:
        feeds: The feeds the staging models read.
        until: Leave out captures their source made at or after this time.
        root: The data directory; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.

    Raises:
        NoInput: The store holds none.
    """
    found = []
    for source in sorted({feed.source for feed in feeds}):
        aside = {
            (each.feed, each.stamp, each.sha256)
            for each in curation.exclusions(source, curated)
        }
        found += [
            capture
            for capture in reading.captures(source, until=until, root=root)
            if any(feed.covers(source, capture.feed) for feed in feeds)
            and (capture.feed, times.stamp(capture.stamp), capture.sha256) not in aside
        ]
    if not found:
        raise NoInput(
            "the store holds no capture a staging model reads, so there is nothing to "
            "build from"
        )
    return _ordered(found)


def named(
    identities: Sequence[Mapping[str, Any]], *, root: Path | None = None
) -> tuple[Capture, ...]:
    """Return the captures a manifest lists.

    Raises:
        NoInput: The store no longer holds one of them.
    """
    wanted = {
        (each["source"], each["feed"], each["stamp"], each["sha256"])
        for each in identities
    }
    found = [
        capture
        for source in sorted({each[0] for each in wanted})
        for capture in reading.captures(source, root=root)
        if (capture.source, capture.feed, times.stamp(capture.stamp), capture.sha256)
        in wanted
    ]
    missing = wanted - {tuple(written(capture).values()) for capture in found}
    if missing:
        lost = "; ".join(" ".join(each) for each in sorted(missing))
        raise NoInput(
            f"the store does not hold {len(missing)} of the captures listed: {lost}"
        )
    return _ordered(found)
