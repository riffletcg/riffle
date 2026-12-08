"""When to ask a feed, learned from its own publish times and its own checks.

A collector's timer fires every so often. At each firing a feed is asked when any of
these holds:

- It is still learning: with no check on record, or fewer than 14 gaps between its
  publishes, every firing asks.
- Its next publish is due. The expected time is the last publish plus the median of the
  last 14 gaps. Asking starts a lead before that and goes on at every firing until the
  publish comes, however late. The lead is the feed's own: the least that would have
  left at most one of its publishes in the last year online before asking began. It goes
  below zero for a feed whose files go online after they are made, and asking then
  starts after the expected time.
- The far interval has passed since its last check. The far checks are the net under the
  expected time: they alone keep the publishes lost to at most one in ten years, even
  when the expected time is wrong. The interval is the longest whole minute that gives
  enough checks inside the feed's shortest recent gap, given how often its checks have
  failed lately; never under the firing interval, and never over an hour, so a publish
  made off schedule that lives an hour is still caught.

A publish counts as online from the later of when it was made and the last check that
did not get it. Using the last miss, not the check that found it, means a publish found
late never teaches the window to open late.
"""

import itertools
import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta
from statistics import median

from riffle.sources import lateness

TARGET = 0.1
"""Publishes a year the far checks may lose: one a decade."""
CONFIDENCE = 0.95
LEAST_CHANCES = 4
LONGEST = timedelta(hours=1)
WEEK = timedelta(days=7)
YEAR = timedelta(days=365)
_NONE = timedelta(0)


@dataclass(frozen=True)
class Plan:
    """Whether a feed is asked at this firing, and when it is asked next if not."""

    ask: bool
    due: datetime
    """When it became, or becomes, due."""
    next: datetime
    expected: datetime | None
    """When its next publish is expected; None until it has 14 gaps."""
    opens: datetime | None
    """When asking at every firing starts: the expected time less the lead."""
    far: timedelta
    gaps: int

    @property
    def learning(self) -> bool:
        """Say whether too few gaps are seen yet for the cadence to be learned."""
        return self.gaps < lateness.LEAST_GAPS


def upper(failures: int, checks: int) -> float:
    """Return the one-sided 95 % upper bound on a rate of failures seen in checks.

    The bound is Clopper and Pearson's exact one, found by bisection: 0 in 90 gives 3.27
    %.
    """
    if failures >= checks:
        return 1.0
    low, high = 0.0, 1.0
    for _v in range(60):
        mid = (low + high) / 2
        at_most = sum(
            math.comb(checks, i) * mid**i * (1 - mid) ** (checks - i)
            for i in range(failures + 1)
        )
        low, high = (mid, high) if at_most > 1 - CONFIDENCE else (low, mid)
    return high


def far(
    made: Sequence[datetime],
    checks: Sequence[tuple[datetime, bool]],
    now: datetime,
    every: timedelta,
    busy: timedelta = _NONE,
) -> timedelta:
    """Return the far interval for a feed.

    Args:
        made: When its publishes were made, oldest first.
        checks: Each check of it, as (when, whether it failed).
        now: The time.
        every: The timer's firing interval, the least the answer can be.
        busy: Its longest fetch, which shortens the life a publish can be caught in.
    """
    gaps = [b - a for a, b in itertools.pairwise(made)]
    if not gaps:
        return every
    life = (
        min(
            g
            for g, end in zip(gaps, made[1:], strict=True)
            if end >= made[-1] - lateness.WINDOW
        )
        - busy
    )
    typical = timedelta(
        seconds=median(g.total_seconds() for g in gaps[-lateness.LEAST_GAPS :])
    )
    recent = [failed for at, failed in checks if now - at <= WEEK]
    # One failure more than seen, so a clean record still leaves a rate above zero.
    rate = upper(sum(recent) + 1, len(recent))
    if rate >= 1 or life <= every or typical <= _NONE:
        return every
    chances = max(
        LEAST_CHANCES, math.ceil(math.log(TARGET / (YEAR / typical)) / math.log(rate))
    )
    return min(
        LONGEST, max(every, timedelta(minutes=(life / chances) // timedelta(minutes=1)))
    )


def expected(made: Sequence[datetime]) -> datetime | None:
    """Return when the next publish is expected; None until the feed has 14 gaps."""
    gap = lateness.usual(made)
    return None if gap is None else made[-1] + gap


def lead(
    made: Sequence[datetime],
    now: datetime,
    online: Mapping[datetime, datetime] | None = None,
) -> timedelta:
    """Return how long before the expected time asking starts.

    Args:
        made: When the feed's publishes were made, oldest first.
        now: The time.
        online: For a publish, by its made time, when it could first have been online.
    """
    online = online or {}
    early = []
    for i in range(lateness.LEAST_GAPS + 1, len(made)):
        if now - made[i] <= lateness.HISTORY:
            guess = expected(made[i - lateness.LEAST_GAPS - 1 : i])
            if guess is not None:
                early.append(guess - online.get(made[i], made[i]))
    early.sort(reverse=True)
    return early[lateness.ALLOWED] if len(early) > lateness.ALLOWED else _NONE


def next_due(
    made: Sequence[datetime],
    checks: Sequence[tuple[datetime, bool]],
    now: datetime,
    every: timedelta,
    busy: timedelta = _NONE,
    online: Mapping[datetime, datetime] | None = None,
) -> Plan:
    """Plan a feed's next asking from its record.

    Args:
        made: When its publishes were made. One made at the same time twice is one
            publish.
        checks: Each check of it, as (when, whether it failed).
        now: The time.
        every: The timer's firing interval.
        busy: Its longest fetch.
        online: For a publish, by its made time, when it could first have been online.
    """
    made = sorted(set(made))
    gaps = max(0, len(made) - 1)
    learning = gaps < lateness.LEAST_GAPS
    interval = every if learning else far(made, checks, now, every, busy)
    last = max((at for at, _failed in checks), default=None)
    due = now if last is None or learning else last + interval
    coming = expected(made)
    opens = None if coming is None else coming - lead(made, now, online)
    if opens is not None:
        due = min(due, opens)
    return Plan(due <= now, due, max(due, now), coming, opens, interval, gaps)
