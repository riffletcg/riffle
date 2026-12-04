"""What the stores hold, as the jobs read it: each feed's publishes and its last attempts.

Nothing here writes, and nothing takes a lock: a job that reports on the collectors never
waits on one.
"""

from collections.abc import Iterator
from dataclasses import dataclass, field
from datetime import datetime

from riffle.captures import log, places, records
from riffle.captures.index import Capture, Index
from riffle.captures.log import Attempt
from riffle.common.errors import Unreadable
from riffle.common.files import Layout

FETCHED = "fetched"
RECENT = 3
"""How many of a feed's last attempts say whether it is failing."""


@dataclass
class Feed:
    """One feed of one source, as the store holds it."""

    source: str
    name: str
    captures: list[Capture] = field(default_factory=list)
    attempts: list[Attempt] = field(default_factory=list)
    """Its last few attempts, oldest first."""

    @property
    def made(self) -> list[datetime]:
        """Return when its publishes were made, oldest first.

        A repeat of the last answer that carries no time of the source's own is a check,
        not a publish, so it is left out.
        """
        return sorted(
            {
                capture.stamp
                for capture in self.captures
                if capture.kind != records.REVISIT or capture.basis != FETCHED
            }
        )

    @property
    def failing(self) -> bool:
        """Say whether its last few attempts all failed."""
        last = self.attempts[-RECENT:]
        return len(last) == RECENT and all(attempt.failed for attempt in last)


def _months(held: places.Store, source: str, back: int) -> Iterator[Attempt]:
    """Read a source's attempts of its newest months on record, oldest first."""
    for month in held.attempted(source)[-back:]:
        path = held.attempts(source, month)
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError) as e:
            raise Unreadable(path, f"cannot be read ({e})") from e
        for line in lines:
            yield log.parse(line, path)


def feeds(layout: Layout) -> list[Feed]:
    """Return every feed the stores hold anything for, with its captures and its last attempts."""
    found: dict[tuple[str, str], Feed] = {}
    for held in places.stores(layout):
        for source in held.sources():
            for name, kept in Index.load(held, source).feeds.items():
                found.setdefault((source, name), Feed(source, name)).captures += kept
            for attempt in _months(held, source, back=2):
                feed = found.setdefault((source, attempt.feed), Feed(source, attempt.feed))
                feed.attempts = [*feed.attempts[-RECENT + 1 :], attempt]
    return [found[key] for key in sorted(found)]


def newest_attempt(layout: Layout) -> datetime | None:
    """Return when the newest attempt on record started; None when there is none."""
    last = [
        attempt.started
        for held in places.stores(layout)
        for source in held.sources()
        for attempt in _months(held, source, back=1)
    ]
    return max(last, default=None)
