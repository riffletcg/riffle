"""Whether a feed is late, judged from its own publish times.

A feed is late once the time since its last publish is more than its margin times the
longest gap it had in the 30 days before that publish. The margin is the feed's own: the
least value, at least 1.25, that would have raised at most one alarm on its gaps over
the last year. A feed regular as a clock keeps 1.25; one whose gaps now and then run
past its month's longest learns a wider margin. Nothing is judged until a feed has 14
gaps.

Why these numbers, from one source's 1,363 gaps over 3.7 years: its normal gaps beat the
longest of the 30 days before them by at most 1.0035 times, and its two late publishes
by 1.2506 and 1.9926 times, so any margin between catches both with no false alarm, and
1.25 leaves the most room for a less regular feed. A window of 30 days recovers sooner
after a late publish than a year does: a year's window missed a publish six hours late,
because one 48-hour gap held the bar up all year. One alarm a year leaves the margin
alone for real late publishes, which are rare, while a feed that runs past 1.25 more
often than that is irregular, not late. From 14 gaps on, a normal gap sets a new record
with chance at most 1 in 15 even with no margin.
"""

import itertools
from collections import deque
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta
from statistics import median

MARGIN = 1.25
WINDOW = timedelta(days=30)
HISTORY = timedelta(days=365)
ALLOWED = 1
LEAST_GAPS = 14


@dataclass(frozen=True)
class Verdict:
    """How a feed stands against its own record."""

    usual: timedelta
    """The median of its last 14 gaps."""
    longest: timedelta
    """The longest gap in the 30 days before its last publish."""
    margin: float
    since: timedelta
    """From its last publish to now."""
    late: bool


def ratios(made: Sequence[datetime]) -> list[tuple[datetime, float]]:
    """Return when each gap after the first 14 ended, and its size against the bar.

    The bar is the longest gap that ended in the 30 days before the gap began. Times are
    sorted, oldest first.
    """
    gaps = [(b - a).total_seconds() for a, b in itertools.pairwise(made)]
    out: list[tuple[datetime, float]] = []
    # Indexes of gaps that have ended and are still in the window, longest first.
    window: deque[int] = deque()
    for i, gap in enumerate(gaps):
        if i:
            while window and gaps[window[-1]] <= gaps[i - 1]:
                window.pop()
            window.append(i - 1)
        while window and made[window[0] + 1] < made[i] - WINDOW:
            window.popleft()
        if i >= LEAST_GAPS and window and gaps[window[0]] > 0:
            out.append((made[i + 1], gap / gaps[window[0]]))
    return out


def margin(made: Sequence[datetime], now: datetime) -> float:
    """Return the feed's margin: the least that allows one alarm in the last year.

    The margin is at least 1.25.
    """
    recent = sorted(
        (ratio for end, ratio in ratios(made) if now - end <= HISTORY), reverse=True
    )
    return max(MARGIN, recent[ALLOWED]) if len(recent) > ALLOWED else MARGIN


def usual(made: Sequence[datetime]) -> timedelta | None:
    """Return the median of a feed's last 14 gaps; None until it has them."""
    if len(made) <= LEAST_GAPS:
        return None
    recent = zip(made[-LEAST_GAPS - 1 :], made[-LEAST_GAPS:], strict=False)
    return timedelta(seconds=median((b - a).total_seconds() for a, b in recent))


def is_late(made: Sequence[datetime], now: datetime) -> Verdict | None:
    """Judge whether a feed published at these times, oldest first, is late now.

    Returns:
        The verdict, or None until the feed has 14 gaps.
    """
    gap = usual(made)
    if gap is None:
        return None
    last = made[-1]
    longest = max(b - a for a, b in itertools.pairwise(made) if b >= last - WINDOW)
    learned = margin(made, now)
    since = now - last
    return Verdict(gap, longest, learned, since, since > longest * learned)
