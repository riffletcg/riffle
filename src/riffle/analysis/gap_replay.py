"""Gap replay: the gaps a feed must show before its far interval alone can be trusted.

A collector asks a feed at every firing of its timer until the feed has shown enough
gaps between its publishes, and then, as a net under the expected time, at least once
each far interval: the longest whole minute that leaves enough checks inside the feed's
shortest recent gap. This analysis asks what the count of gaps should be. For each g in
a range it replays, on each feed's own publish times, a schedule that asks at every
firing until the feed has g gaps and then by the far interval alone, the expected-time
window left out so that only the far checks protect the feed. A publish is missed when
the next one replaces it before any check sees it. For each g it gives the publishes
missed, the requests a day, how late each publish was seen, and the closest call: the
smallest ratio of a gap to the far interval in force when it began.

The far rule is copied here, so the replay checks the collector's code rather than being
it; a test holds the copy to the code on random histories. Publish times are read from
the build manifests, which name every capture each build read by its source, feed, and
stamp, and never from the capture store. Each replay starts the timer at a random phase
drawn from the run's seed, the same phases for every g, so the g are compared on the
same draws.

The second question is how often a gap is the shortest yet. If a feed's gaps were
independent and alike, gap g + 1 would be shorter than all g before it with chance 1 /
(g + 1); the share of feeds whose gap g + 1 was such a record low is set beside that
bound, with its interval.
"""

import math
import random
from bisect import bisect_left
from collections import defaultdict, deque
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta
from functools import cache
from itertools import pairwise
from pathlib import Path
from statistics import median

import riffle.build as build
from riffle.analysis import charts, run_record, statistics
from riffle.analysis.charts import Chart, Series
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context, Parameter, Refused
from riffle.build import manifests
from riffle.common import files, hashing, times

# The far rule's constants, as the collector's cadence and lateness modules set them.
TARGET = 0.1
CONFIDENCE = 0.95
LEAST_CHANCES = 4
LONGEST = timedelta(hours=1)
WEEK = timedelta(days=7)
YEAR = timedelta(days=365)
WINDOW = timedelta(days=30)
LEAST_GAPS = 14
_NONE = timedelta(0)
DAY = timedelta(days=1)
MINUTE = timedelta(minutes=1)


@cache
def upper(failures: int, checks: int) -> float:
    """Return the one-sided 95 % Clopper–Pearson upper bound on a failure rate.

    The bound is found by bisection.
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
    """Return a feed's far interval, by the collector's rule.

    Args:
        made: When its publishes were made, oldest first.
        checks: Each check of it, as (when, whether it failed).
        now: The time.
        every: The timer's firing interval, the least the answer can be.
        busy: Its longest fetch, which shortens the life a publish can be caught in.
    """
    gaps = [b - a for a, b in pairwise(made)]
    if not gaps:
        return every
    life = (
        min(
            gap
            for gap, end in zip(gaps, made[1:], strict=True)
            if end >= made[-1] - WINDOW
        )
        - busy
    )
    typical = timedelta(
        seconds=median(gap.total_seconds() for gap in gaps[-LEAST_GAPS:])
    )
    recent = [failed for at, failed in checks if now - at <= WEEK]
    rate = upper(sum(recent) + 1, len(recent))
    if rate >= 1 or life <= every or typical <= _NONE:
        return every
    chances = max(
        LEAST_CHANCES, math.ceil(math.log(TARGET / (YEAR / typical)) / math.log(rate))
    )
    return min(LONGEST, max(every, timedelta(minutes=(life / chances) // MINUTE)))


def _recent(made: Sequence[datetime]) -> Sequence[datetime]:
    """Return the tail of the publishes that the far rule reads.

    It holds the last 30 days' gaps, and the last 14 gaps.
    """
    start = max(
        0, min(bisect_left(made, made[-1] - WINDOW) - 1, len(made) - LEAST_GAPS - 1)
    )
    return made[start:]


@dataclass(frozen=True)
class Replayed:
    """One replay of one feed.

    Attributes:
        missed: Each publish no check saw, with the gap until the one that replaced it.
        latencies: How long after it was made each publish seen was seen, in minutes.
        checks: The checks made.
        days: The days replayed.
        closest: The smallest ratio of a gap of a firing or more to the far interval in
            force when it began; None when there is none.
    """

    missed: tuple[tuple[datetime, timedelta], ...]
    latencies: tuple[float, ...]
    checks: int
    days: float
    closest: float | None


def replay(
    made: Sequence[datetime],
    g: int,
    every: timedelta,
    start: datetime,
    failures: float = 0.0,
    draw: random.Random | None = None,
) -> Replayed:
    """Replay asking every firing until g gaps are seen, then the far interval alone.

    Args:
        made: The feed's publish times, oldest first; each is online until the next is
            made.
        g: The gaps seen before the far interval is trusted.
        every: The timer's firing interval.
        start: The first firing.
        failures: The chance that a check fails and sees nothing.
        draw: Draws the failures.
    """
    draw = draw or random.Random(0)  # noqa: S311
    end = made[-1] + DAY
    now, interval, due = start, every, start
    kept: list[datetime] = []
    checks: deque[tuple[datetime, bool]] = deque()
    seen, asked = -1, 0
    missed: list[tuple[datetime, timedelta]] = []
    latencies: list[float] = []
    in_force: dict[int, timedelta] = {}
    while now < end:
        if len(kept) <= g or now >= due:
            asked += 1
            checks.append((now, draw.random() < failures))
            while now - checks[0][0] > WEEK:
                checks.popleft()
            if not checks[-1][1]:
                current = seen
                while current + 1 < len(made) and made[current + 1] <= now:
                    current += 1
                for i in range(seen + 1, current + 1):
                    in_force[i] = interval
                missed += [
                    (made[i], made[i + 1] - made[i]) for i in range(seen + 1, current)
                ]
                if current > seen:
                    latencies.append((now - made[current]) / MINUTE)
                    kept.append(made[current])
                    seen = current
            if len(kept) > g:
                interval = far(_recent(kept), checks, now, every)
                due = now + interval
        now += (
            every if len(kept) <= g else every * max(1, math.ceil((due - now) / every))
        )
    calls = [
        (made[i + 1] - made[i]) / in_force[i]
        for i in range(len(made) - 1)
        if i in in_force and made[i + 1] - made[i] >= every
    ]
    return Replayed(
        tuple(missed),
        tuple(latencies),
        asked,
        (end - made[0]) / DAY,
        min(calls, default=None),
    )


def records(histories: Iterable[Sequence[datetime]], g: int) -> tuple[int, int]:
    """Return how many feeds' gap g + 1 was shorter than every earlier gap.

    Also return how many feeds have a gap g + 1.
    """
    lows = n = 0
    for made in histories:
        gaps = [b - a for a, b in pairwise(made)]
        if len(gaps) > g:
            n += 1
            lows += gaps[g] < min(gaps[:g])
    return lows, n


def histories(
    root: Path | None,
) -> tuple[dict[str, list[datetime]], list[run_record.Input]]:
    """Return each feed's publish times and each manifest read, from every kept build.

    A feed is named by its source and feed, as ``source/feed``; a publish is a capture's
    stamp.
    """
    made: dict[str, set[datetime]] = defaultdict(set)
    read = []
    for build_id in build.builds(root=root):
        held = build.manifest(build_id, root=root)
        path = files.layout(root).builds / build_id / manifests.NAME
        read.append(
            run_record.Input(
                f"build {build_id} manifest", hashing.sha256(path), build_id
            )
        )
        for each in held.get("inputs", ()):
            made[f"{each['source']}/{each['feed']}"].add(times.parse(each["stamp"]))
    return {feed: sorted(each) for feed, each in sorted(made.items())}, read


@dataclass(frozen=True)
class Row:
    """What a schedule trusted from g gaps did over every feed.

    Its counts are the mean over the phases.
    """

    g: int
    missed: float
    short: float
    """Of the missed, those that lived less than a firing.

    No schedule can promise to see them."""
    requests: float
    """Requests a day over every feed."""
    median: float | None
    p99: float | None
    closest: float | None
    closest_feed: str | None


def _quantile(ordered: Sequence[float], q: float) -> float | None:
    return ordered[min(len(ordered) - 1, int(q * len(ordered)))] if ordered else None


def summarize(g: int, done: Mapping[str, Sequence[Replayed]], every: timedelta) -> Row:
    """Sum one g's replays over the feeds, and take the mean over the phases."""
    phases = max(len(each) for each in done.values())
    lost = [gap for each in done.values() for one in each for _at, gap in one.missed]
    waits = sorted(
        wait for each in done.values() for one in each for wait in one.latencies
    )
    calls = [
        (one.closest, feed)
        for feed, each in done.items()
        for one in each
        if one.closest is not None
    ]
    closest = min(calls, default=(None, None))
    return Row(
        g,
        len(lost) / phases,
        sum(gap < every for gap in lost) / phases,
        sum(one.checks / one.days for each in done.values() for one in each) / phases,
        median(waits) if waits else None,
        _quantile(waits, 0.99),
        closest[0],
        closest[1],
    )


def _limits(context: Context) -> tuple[range, int, timedelta, float]:
    held = context.parameters
    if (
        not 1 <= held["least"] <= held["most"]
        or held["phases"] < 1
        or held["every"] < 1
    ):
        raise Refused(
            "gap-replay takes 1 <= least <= most, at least one phase, and a firing of "
            "a minute or more"
        )
    if not 0 <= held["failures"] < 1:
        raise Refused("failures is a chance, at least 0 and under 1")
    return (
        range(held["least"], held["most"] + 1),
        held["phases"],
        held["every"] * MINUTE,
        held["failures"],
    )


def run(context: Context) -> Report:
    """Replay every feed for each g, and set the record lows beside their bound."""
    gs, phases, every, failures = _limits(context)
    found, read = histories(context.root)
    feeds = {feed: made for feed, made in found.items() if len(made) > 1}
    seed = context.seed or 0
    by_g = {}
    for g in gs:
        done: dict[str, list[Replayed]] = {}
        for feed, made in feeds.items():
            done[feed] = []
            for phase in range(phases):
                draw = statistics.stream(seed, phase)
                done[feed].append(
                    replay(
                        made, g, every, made[0] + every * draw.random(), failures, draw
                    )
                )
        by_g[g] = (summarize(g, done, every), done)
    rows = [row for row, _done in by_g.values()]
    at = min(max(LEAST_GAPS, gs.start), gs.stop - 1)
    shares = {g: statistics.wilson(*records(feeds.values(), g), "feeds") for g in gs}
    tables = [
        Table(
            "by-g",
            "One row a g: over every feed, the mean over the phases of the publishes "
            "missed, those of them that lived less than a firing, and the requests a "
            "day; how many minutes after it was made a publish was seen, at the median "
            "and the 99th percentile; and the closest call, with its feed.",
            (
                "g",
                "missed",
                "missed under a firing",
                "requests a day",
                "latency median",
                "latency p99",
                "closest call",
                "closest feed",
            ),
            [
                (
                    row.g,
                    row.missed,
                    row.short,
                    row.requests,
                    row.median,
                    row.p99,
                    row.closest,
                    row.closest_feed,
                )
                for row in rows
            ],
        ),
        Table(
            "feeds",
            f"One row a feed at g = {at}: its publishes, the mean over the phases of "
            "those missed and of its requests a day, and its closest call.",
            ("feed", "publishes", "missed", "requests a day", "closest call"),
            [
                (
                    feed,
                    len(feeds[feed]),
                    sum(len(one.missed) for one in each) / phases,
                    sum(one.checks / one.days for one in each) / phases,
                    min(
                        (one.closest for one in each if one.closest is not None),
                        default=None,
                    ),
                )
                for feed, each in by_g[at][1].items()
            ]
            if feeds
            else [],
        ),
        Table(
            "records",
            "One row a g: of the feeds with at least g + 1 gaps (n), how many had a "
            "gap g + 1 shorter than every gap before it, that share with its interval, "
            "and the bound 1 / (g + 1) it would have if the gaps were independent and "
            "alike.",
            (
                "g",
                "record lows",
                "n",
                "share",
                "interval_low",
                "interval_high",
                "method",
                "method_version",
                "bound",
            ),
            [
                (
                    g,
                    round((share.value or 0) * share.n),
                    share.n,
                    share.value,
                    share.interval_low,
                    share.interval_high,
                    share.method,
                    share.method_version,
                    1 / (g + 1),
                )
                for g, share in shares.items()
            ],
            estimates=True,
        ),
    ]
    return Report(
        "Gap replay",
        [
            f"Feeds replayed: {len(feeds)}, their publish times read from {len(read)} "
            "build manifests, replayed with a far-only schedule trusted from g = "
            f"{gs.start} to {gs.stop - 1} gaps, a firing every {every // MINUTE} "
            f"minutes, at {phases} phases of the timer each."
        ],
        tables,
        _charts(rows, shares),
        [
            Decision(
                "The range of g",
                f"{gs.start} to {gs.stop - 1}",
                "the least and most parameters",
                "The parameters.",
            ),
            Decision(
                "The firing interval",
                f"{every // MINUTE} minutes",
                "the collector's timer, the every parameter",
                "A timer that fires at another interval.",
            ),
            Decision(
                "The expected-time window",
                "left out",
                "the question is what the far checks alone protect",
                "A question about the schedule as built.",
            ),
            Decision(
                "Failed checks and fetch time",
                f"a check fails with chance {failures}; no fetch time is taken off a "
                "gap",
                "the manifests keep publish times, not checks or fetches",
                "A log of checks beside the manifests.",
            ),
            Decision(
                "The publishes",
                "every capture stamp any kept build read, by source and feed",
                "a build names each capture it read, and the capture store is not this "
                "analysis's to read",
                "A publish no kept build read is not seen, so a short-lived one may be "
                "missing from the history.",
            ),
            Decision(
                "The phases",
                f"{phases} random phases of the timer, the same for every g",
                "a miss depends on where the firings fall; the same draws for every g "
                "compare them fairly",
                "The phases parameter.",
            ),
        ],
        [
            Source(
                "Clopper, C. J., and Pearson, E. S. (1934). The use of confidence or "
                "fiducial limits illustrated in the case of the binomial. Biometrika "
                "26(4), 404–413",
                "https://doi.org/10.1093/biomet/26.4.404",
            ),
            Source(
                "Glick, N. (1978). Breaking records and breaking boards. The American "
                "Mathematical Monthly 85(1), 2–26",
                "https://doi.org/10.1080/00029890.1978.11994501",
            ),
            Source(
                "Riffle's collector schedule, the far rule",
                "riffle.sources.cadence.far",
            ),
        ],
        inputs=read,
        generator=statistics.GENERATOR,
    )


def _charts(
    rows: Sequence[Row], shares: Mapping[int, statistics.Estimate]
) -> list[Chart]:
    shown = []
    if rows:
        title = "Publishes missed, by g"
        alt = (
            "The publishes missed over every feed, the mean over the phases, for each "
            "g: " + "; ".join(f"g {row.g}, {row.missed:.1f}" for row in rows) + "."
        )
        shown.append(
            Chart(
                "missed",
                title,
                alt,
                "Across is g, the gaps a feed shows before its far interval is "
                "trusted; up is the publishes missed over every feed.",
                "One count over a range of g reads best as a line.",
                "A publish that lived less than a firing is counted too; the table "
                "gives those apart.",
                charts.line(
                    title,
                    alt,
                    "g",
                    "publishes missed",
                    [Series("missed", [(row.g, row.missed) for row in rows])],
                ),
                "by-g",
            )
        )
    known = {g: share for g, share in shares.items() if share.value is not None}
    if known:
        title = "Record-low gaps against 1 / (g + 1)"
        alt = (
            "The share of feeds whose gap g + 1 was the shortest yet, with its 95 % "
            "interval, against 1 / (g + 1): "
            + "; ".join(
                f"g {g}, {share.value:.2f} of {share.n} against {1 / (g + 1):.2f}"
                for g, share in known.items()
            )
            + "."
        )
        observed = Series(
            "observed",
            [(g, share.value or 0.0) for g, share in known.items()],
            [
                (share.interval_low or 0.0, share.interval_high or 0.0)
                for share in known.values()
            ],
        )
        bound = Series("1 / (g + 1)", [(g, 1 / (g + 1)) for g in known])
        shown.append(
            Chart(
                "records",
                title,
                alt,
                "Across is g; up is the share of feeds whose gap g + 1 was shorter "
                "than every gap before it, its band the 95 % Wilson interval, beside "
                "the line 1 / (g + 1).",
                "A share and its bound over a range of g read best as two lines.",
                "The feeds are few, so the band is wide; a share under the bound means "
                "short gaps come early.",
                charts.line(title, alt, "g", "share of feeds", [observed, bound]),
                "records",
            )
        )
    return shown


ANALYSIS = Analysis(
    "gap-replay",
    "How many gaps a feed must show before its far interval alone can be trusted: a "
    "far-only schedule replayed on each feed's publish times for each g, and "
    "record-low gaps against 1 / (g + 1).",
    (),
    run,
    (
        Parameter("least", int, 2, "The smallest g replayed."),
        Parameter("most", int, 30, "The largest g replayed."),
        Parameter(
            "phases", int, 5, "The random phases of the timer each g is replayed at."
        ),
        Parameter("every", int, 5, "The timer's firing interval, in minutes."),
        Parameter(
            "failures", float, 0.0, "The chance that a check fails and sees nothing."
        ),
    ),
    seeded=True,
)
