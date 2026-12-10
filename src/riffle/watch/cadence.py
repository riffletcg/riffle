"""When a watch asks a source that limits its requests.

It's learned from the list's own publish times and its own checks: tcgcsv asks for under
10,000 requests a day, so once a list's schedule is learned its watch doesn't ask at
every firing, and neither do Cardmarket's, MTGJSON's or GoatBots'.

The rule is riffle.sources.cadence's, at a watch job's interval, EVERY: a list is asked
while it's learning, once its next list is due (its expected time less its lead), and
when its far interval has passed since its last check. The far interval is the longest
whole minute c with N · f^⌊L/c⌋ ≤ TARGET and at least LEAST_CHANCES checks in L, but
never over LONGEST, where L is its shortest gap in the 30 days before its last list less
its longest fetch, N its lists a year, and f the CONFIDENCE upper bound on its checks'
failure rate over the last WEEK, counting one failure more than seen. A list counts as
online from the later of when it was made and the last check that didn't get it
(riffle.watch.watching.online).

Why these:

- The median of 14 gaps: replayed on GoatBots' 1,349 publishes, it put a list 4 s from
  where it came typically and 5.3 minutes at the 99th percentile, missing by more than
  10 minutes 4 times in 3.7 years. The mean of the same gaps missed 8 times, and the
  last gap 20: one late publish throws it a day off.
- The lead: on the same replay, 1.4 minutes typically and 5.4 at most. It kept 99% of
  lists within one firing of their publish, as a 30-minute lead did, with half the
  requests; with no lead the 99th percentile was 7.7 minutes.
- Online from the last check that didn't get a list, not from the check that got it: a
  list found late would open the next window late, where its first check finds the list
  at once, so the window would never learn the list was online sooner. The last miss is
  at most when the list went online, so the window opens no later than the lists' true
  times would open it: the bound's error costs requests, never a late find. And the
  delay is learned in the lead, not beside it, so at most one list a year comes before
  its window, not one for each. This machine's clock against the source's is learned
  there too.
- The far interval comes from each list's own log. On tcgcsv it would settle near 6
  hours once a week of checks is logged; the ceiling makes it an hour: about 24 requests
  a day, against 288 at every firing. A failed check shortens it.
- At least LEAST_CHANCES: a list leaves learning with a clean week of checks at every
  firing, which needs only 2 chances, L/2, 12 hours on a daily list. Cardmarket's second
  guide of 2026-09-30 lived 0.29 L: a quarter meets it and a half doesn't.
- Never over LONGEST: the window finds a list on its schedule, and the far checks are
  for one published off it. One at a random time in a gap of L lives under c with chance
  c/L and is then missed with chance 1 - life/c, so c/(2L) of them are lost: 1 in 8 at
  L/4, about 1 in 45 at an hour on a daily list. A learned schedule can't see the lists
  it misses (a missed list leaves a long gap, not a short one), so the record can't say
  they're rare.
- No far interval before 14 gaps: it stands on the shortest gap seen, and with g gaps
  seen the chance the next is shorter than all of them is 1/(g+1). From one gap of a day
  it was 3 hours after a dozen clean checks; on 2026-09-30 Cardmarket published a second
  guide 7 hours after its first. A list replaced between two checks can't be fetched
  again; a check that finds nothing new is a conditional request answered without a
  body. 14 is the count the expected time already waits for (lateness.LEAST_GAPS): the
  next gap is shorter than every one seen 1 time in 15.
"""

from collections.abc import Mapping, Sequence
from datetime import datetime, timedelta

from riffle.sources import cadence
from riffle.sources.cadence import (
    CONFIDENCE,
    LEAST_CHANCES,
    LONGEST,
    TARGET,
    WEEK,
    YEAR,
    Plan,
    expected,
    lead,
    upper,
)

__all__ = [
    "CONFIDENCE",
    "EVERY",
    "LEAST_CHANCES",
    "LONGEST",
    "TARGET",
    "WEEK",
    "YEAR",
    "Plan",
    "expected",
    "far",
    "lead",
    "plan",
    "upper",
]

# A watch job's interval: a Mana Pool list lasts about 30 minutes, six tries.
EVERY = timedelta(minutes=5)


def far(
    made: Sequence[datetime],
    checks: Sequence[tuple[datetime, bool]],
    now: datetime,
    busy: timedelta = timedelta(0),
) -> timedelta:
    """Return a list's far interval at EVERY (riffle.sources.cadence.far)."""
    return cadence.far(made, checks, now, EVERY, busy)


def plan(
    made: Sequence[datetime],
    checks: Sequence[tuple[datetime, bool]],
    now: datetime,
    busy: timedelta = timedelta(0),
    online: Mapping[datetime, datetime] | None = None,
) -> Plan:
    """Plan a list's next asking at EVERY (riffle.sources.cadence.next_due)."""
    return cadence.next_due(made, checks, now, EVERY, busy, online)
