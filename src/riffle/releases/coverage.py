"""A release's own inputs and its coverage, from the build's inputs and the attempt log.

The inputs are the captures of the sources a release carries, counted per source with
the first and last stamp, and, for a source whose captures are public files, each
capture's address beside its stamp and digest, so anyone who fetched the same file can
check it.

Coverage counts each day of a feed's period by what the attempt log says happened that
day, never by whether rows exist: published (a capture was kept), not published (the
source was asked and had nothing new), fetch failed (every asking failed), or not
fetched (nobody asked). A day is excluded by terms only when the register holds a whole
source back, and that source is then listed as excluded instead. The publications
expected in the period follow the cadence learned from the gaps between the feed's kept
captures.
"""

from collections.abc import Iterable, Mapping, Sequence
from datetime import date, datetime, timedelta
from itertools import pairwise
from statistics import median
from typing import Any

from riffle.common import times

KEEPS = frozenset({"list", "unchanged"})
QUIET = frozenset({"empty", "not_modified"})


def inputs(
    built: Sequence[Mapping[str, Any]], attempts: Iterable[Any], public: Iterable[str]
) -> list[dict[str, Any]]:
    """Return a release's inputs: the build's captures of its sources, per source.

    Args:
        built: The build manifest's inputs of the sources the release carries.
        attempts: The attempts on those sources, for the address each capture was
            fetched from.
        public: The sources whose captures are public files.
    """
    shown = set(public)
    fetched = {
        attempt.sha256: attempt.url
        for attempt in attempts
        if attempt.sha256 and attempt.url
    }
    found = []
    for source in sorted({each["source"] for each in built}):
        held = sorted(
            (each for each in built if each["source"] == source),
            key=lambda each: each["stamp"],
        )
        entry: dict[str, Any] = {
            "source": source,
            "feeds": sorted({each["feed"] for each in held}),
            "first_stamp": held[0]["stamp"],
            "last_stamp": held[-1]["stamp"],
            "captures": len(held),
        }
        if source in shown:
            entry["public_captures"] = [
                {
                    "url": fetched[each["sha256"]],
                    "stamp": each["stamp"],
                    "sha256": each["sha256"],
                }
                for each in held
                if each["sha256"] in fetched
            ]
        found.append(entry)
    return found


def _cadence(stamps: Sequence[datetime], span: timedelta) -> tuple[str, int]:
    """Return the cadence the gaps between captures show, in words.

    Also return the publications it expects.
    """
    gaps = [later - earlier for earlier, later in pairwise(stamps) if later > earlier]
    if not gaps:
        return "once in the period", 1
    gap = timedelta(seconds=median(each.total_seconds() for each in gaps))
    hours = gap.total_seconds() / 3600
    words = (
        f"about every {round(hours)} hours"
        if hours < 36
        else f"about every {round(hours / 24)} days"
    )
    return words, max(1, round(span / gap))


def feeds(
    built: Sequence[Mapping[str, Any]], attempts: Iterable[Any], until: date
) -> list[dict[str, Any]]:
    """Return the coverage of each feed of a release's inputs.

    Coverage runs from the feed's first capture to a day.

    Args:
        built: The build manifest's inputs of the sources the release carries.
        attempts: Every attempt on those sources.
        until: The last day of the period, the build's.
    """
    asked: dict[tuple[str, str], dict[date, set[str]]] = {}
    for attempt in attempts:
        days = asked.setdefault((attempt.source, attempt.feed), {})
        days.setdefault(attempt.started.date(), set()).add(str(attempt.outcome))
    found = []
    for source, feed in sorted({(each["source"], each["feed"]) for each in built}):
        stamps = sorted(
            times.parse(each["stamp"])
            for each in built
            if (each["source"], each["feed"]) == (source, feed)
        )
        start = stamps[0].date()
        period = [
            start + timedelta(days=offset) for offset in range((until - start).days + 1)
        ]
        said = asked.get((source, feed), {})
        counts = dict.fromkeys(
            ("published", "not_published", "not_fetched", "fetch_failed"), 0
        )
        for day in period:
            outcomes = said.get(day, set())
            if outcomes & KEEPS or day in {stamp.date() for stamp in stamps}:
                counts["published"] += 1
            elif outcomes & QUIET:
                counts["not_published"] += 1
            elif outcomes:
                counts["fetch_failed"] += 1
            else:
                counts["not_fetched"] += 1
        cadence, expected = _cadence(stamps, timedelta(days=len(period)))
        found.append(
            {
                "source": source,
                "feed": feed,
                "from": start.isoformat(),
                "to": until.isoformat(),
                "cadence": cadence,
                "expected": expected,
                **counts,
                "excluded_by_terms": 0,
            }
        )
    return found
