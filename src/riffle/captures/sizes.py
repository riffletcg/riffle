"""How large each source is: as kept, as served, and after content decoding.

Three sizes say three things. What is kept is what the store grows by: a record for each
new answer, and a short one for an answer that only repeats the last. What was served is
what the source sent, every time it sent a body, repeats included: the store's size had
every answer been kept whole. What it decodes to is the same answers unpacked, which is
what a reader of them has to hold.

Sizes are counted over the days from a source's first attempt to its last, so a store
that holds a week gives a week's rate.
"""

from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path

from riffle.captures import log, reading
from riffle.captures.index import Capture, Index
from riffle.captures.log import Attempt
from riffle.captures.places import stores
from riffle.common import files

DAY = timedelta(days=1)
YEAR = 365


@dataclass(frozen=True)
class Size:
    """One source's sizes over the days the store holds for it."""

    source: str
    since: datetime
    until: datetime
    captures: int
    answers: int
    """Attempts that came back with a body, whether or not it was new."""
    kept: int
    """Bytes of records written."""
    served: int
    """Bytes of every body as it was served."""
    decoded: int
    """Bytes of every body after content decoding."""

    @property
    def days(self) -> float:
        """Return the span measured, in days, and a day at least.

        One run then does not read as a rate.
        """
        return max(1.0, (self.until - self.since) / DAY)

    def a_day(self, count: int) -> float:
        """Return a count over the span measured as a rate a day."""
        return count / self.days

    def a_year(self, count: int) -> float:
        """Return a count over the span measured as a rate a year."""
        return self.a_day(count) * YEAR


def sizes(
    since: datetime | None = None,
    until: datetime | None = None,
    *,
    root: Path | None = None,
) -> list[Size]:
    """Measure every source the stores hold, by name.

    Every kept body is read once to find what it decodes to, so on a large store this
    takes as long as reading the store does.

    Args:
        since: Leave out what was asked before this time.
        until: Leave out what was asked at or after this time.
        root: The data directory; the one in use when not given.
    """
    layout = files.layout(root)
    kept: dict[str, list[Capture]] = {}
    asked: dict[str, list[Attempt]] = {}
    unpacked: dict[str, int] = {}
    for held in stores(layout):
        for source in held.sources():
            index = Index.load(held, source)
            mine = [c for c in index.captures() if reading._within(c.at, since, until)]
            for capture in mine:
                if capture.sha256 not in unpacked:
                    loaded = reading.load(capture, root=layout.root, index=index)
                    unpacked[capture.sha256] = len(reading.unpacked(capture, loaded))
            kept.setdefault(source, []).extend(mine)
            asked.setdefault(source, []).extend(
                a
                for a in log.read(held, source)
                if reading._within(a.started, since, until)
            )
    found = []
    for source in sorted(kept):
        answers = [a for a in asked[source] if a.bytes and not a.failed]
        when = [a.started for a in asked[source]] + [c.at for c in kept[source]]
        if when:
            found.append(
                Size(
                    source=source,
                    since=min(when),
                    until=max(when),
                    captures=len(kept[source]),
                    answers=len(answers),
                    kept=sum(capture.length for capture in kept[source]),
                    served=sum(a.bytes or 0 for a in answers),
                    decoded=sum(
                        unpacked.get(a.sha256 or "", a.bytes or 0) for a in answers
                    ),
                )
            )
    return found
