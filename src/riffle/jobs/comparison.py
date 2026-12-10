"""The shadow's daily comparison of each feed.

What the platform kept stands beside what the earlier system kept.

While the earlier collectors still fetch, the exchanges they record are read into the
store, and the earlier system's own attempt log and kept files are brought in by the
migration. Both sides' records of a feed then stand in the store side by side: the
platform's, written by the read-in or by its own collector, and the earlier system's,
written by the migration. This compares them, feed by feed, by the bytes each side kept.

The rule. A publication is bytes a side kept for a feed as new, known by their SHA-256:
for the platform, each capture that is not a revisit; for the earlier system, each file
the migration brought in and each line of its log that kept new bytes and says their
SHA-256. A publication one side kept while the other side's record of the feed was
running, from its first line to its last, is clean when the other side kept the same
bytes for the same feed, and a difference when it did not. Outside that span there is
nothing to judge it against, so it is neither. A difference is explained when an entry
of the expected-differences file names its feed and the side that alone kept it, with a
reason and the date the entry was written; one that is not explained restarts the feed's
count toward parity.

    compare(day, root)     compare every feed the shadow holds through the end of a day
    expected(root)         the expected differences, as their file lists them

Each day judges the whole record again, through the end of the day compared, so
comparing the same day twice writes the same evidence. When the shadow began comparing a
feed, and whether its offline replay passed, are kept as they were written.

What is compared is what each side kept, not the tables built from it. Comparing the
built tables with the earlier system's needs a file naming each new table's counterpart
and a reader of the earlier system's database, and neither is part of the platform.
"""

from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime, time, timedelta
from fnmatch import fnmatchcase
from pathlib import Path

from riffle.captures import Attempt, Capture, attempts, captures, places
from riffle.captures.records import REVISIT
from riffle.captures.shadow import UNNAMED
from riffle.captures.writing import COLLECTOR, MIGRATION, RECORDER
from riffle.common import files
from riffle.common.errors import Unreadable
from riffle.jobs import cutover
from riffle.jobs.cutover import Evidence
from riffle.sources.contract import Outcome

EXPECTED = "expected.toml"
PLATFORM, EARLIER = "platform only", "earlier system only"
"""Which side alone kept a publication."""
OURS = frozenset({RECORDER, COLLECTOR})
"""Who writes the platform's side.

That is the read-in of recorded exchanges, and the platform's own collector."""
YEAR = timedelta(days=365)

Kept = tuple[datetime, str]
"""One publication: when it was kept, and its SHA-256."""


@dataclass(frozen=True)
class Expected:
    """An intended difference: a feed pattern, the one side that keeps it, and why."""

    feed: str
    side: str
    reason: str
    written: date


@dataclass(frozen=True)
class Difference:
    """A publication only one side kept, and why it's expected; none if unexplained."""

    feed: str
    side: str
    at: datetime
    sha256: str
    reason: str = ""


@dataclass(frozen=True)
class Compared:
    """What comparing through the end of a day found, for the feeds compared."""

    start: datetime
    through: datetime
    evidence: dict[str, Evidence]
    differences: tuple[Difference, ...]

    def on_the_day(self, at: datetime) -> bool:
        """Say whether a time falls in the day compared."""
        return self.start <= at < self.through


def expected(root: Path | None = None) -> list[Expected]:
    """Return the expected differences; none when the file is not there.

    Raises:
        Unreadable: The file is not TOML, or an entry lacks its feed, side, reason, or
            date.
    """
    path = files.layout(root).cutover / EXPECTED
    entries = (files.read_toml(path) or {}).get("expected", [])
    found = []
    for number, entry in enumerate(entries, 1):
        lacking = [
            what
            for what, given in (
                ("a feed", isinstance(entry.get("feed"), str)),
                (
                    f"a side, {PLATFORM!r} or {EARLIER!r}",
                    entry.get("side") in (PLATFORM, EARLIER),
                ),
                ("a reason", str(entry.get("reason") or "").strip() != ""),
                ("a date", isinstance(entry.get("date"), date)),
            )
            if not given
        ]
        if lacking:
            raise Unreadable(
                path, f"has an entry, number {number}, that lacks {', '.join(lacking)}"
            )
        found.append(
            Expected(entry["feed"], entry["side"], entry["reason"], entry["date"])
        )
    return found


def _sources(root: Path | None) -> list[str]:
    return sorted(
        {
            source
            for held in places.stores(files.layout(root))
            for source in held.sources()
        }
    )


def _by_feed[T: (Capture, Attempt)](items: Iterable[T]) -> dict[str, list[T]]:
    grouped: dict[str, list[T]] = {}
    for each in items:
        grouped.setdefault(each.feed, []).append(each)
    return grouped


def _judged(
    kept: Iterable[Kept], other: Iterable[Kept], span: Sequence[datetime]
) -> tuple[list[datetime], dict[str, datetime]]:
    """Judge one side's publications against the other's, within the other's record.

    Returns:
        When each publication the other side kept too was kept; and the first time each
        publication the other side did not keep was kept, by its SHA-256.
    """
    same = {sha256 for _at, sha256 in other}
    clean: list[datetime] = []
    alone: dict[str, datetime] = {}
    for at, sha256 in sorted(kept):
        if span and min(span) <= at <= max(span):
            if sha256 in same:
                clean.append(at)
            else:
                alone.setdefault(sha256, at)
    return clean, alone


def _feed(
    name: str,
    held: Sequence[Capture],
    tried: Sequence[Attempt],
    explained: Sequence[Expected],
    start: datetime,
    before: Evidence | None,
) -> tuple[Evidence, list[Difference]]:
    """Compare one feed's two sides through the end of the day that starts at ``start``.

    Args:
        name: The feed, as ``source/feed``.
        held: Its captures that are not revisits.
        tried: Its attempt lines.
        explained: The expected differences.
        start: The start of the day compared.
        before: Its evidence as written before, if any.
    """
    ours = [each for each in held if each.capturer in OURS]
    mine = [each for each in tried if each.capturer in OURS]
    earlier = [each for each in tried if each.capturer == MIGRATION]
    migrated = [each for each in held if each.capturer == MIGRATION]
    our_kept = [(each.at, each.sha256) for each in ours]
    their_kept = [(each.at, each.sha256) for each in migrated] + [
        (each.started, each.sha256)
        for each in earlier
        if each.outcome == Outcome.LIST and each.sha256
    ]
    their_span = [each.started for each in earlier] + [each.at for each in migrated]
    clean, platform = _judged(our_kept, their_kept, their_span)
    alone = _judged(their_kept, our_kept, [each.started for each in mine])[1]
    found = [
        Difference(name, side, at, sha256, _reason(name, side, explained))
        for side, only in ((PLATFORM, platform), (EARLIER, alone))
        for sha256, at in only.items()
    ]
    year = start + timedelta(days=1) - YEAR
    evidence = Evidence(
        name,
        before.started if before else start,
        tuple(sorted({each.stamp for each in ours})),
        tuple(clean),
        tuple(sorted({each.at for each in found if not each.reason})),
        frozenset(each.outcome for each in mine),
        frozenset(each.outcome for each in earlier if each.started >= year),
        before.replayed if before else False,
    )
    return evidence, found


def _reason(feed: str, side: str, explained: Sequence[Expected]) -> str:
    return next(
        (
            each.reason
            for each in explained
            if each.side == side and fnmatchcase(feed, each.feed)
        ),
        "",
    )


def compare(day: date, root: Path | None = None) -> Compared:
    """Compare each feed the shadow holds through a day's end, keeping its evidence.

    A feed the shadow holds is one the platform has an attempt line for, from the
    read-in or its own collector. Evidence already written for a feed not compared now
    is kept as it is.

    Raises:
        Unreadable: The expected-differences file, the store, or the evidence cannot be
            read.
    """
    start = datetime.combine(day, time(), UTC)
    through = start + timedelta(days=1)
    explained = expected(root)
    before = cutover.evidence(root)
    evidence: dict[str, Evidence] = {}
    differences: list[Difference] = []
    for source in _sources(root):
        held = _by_feed(
            each
            for each in captures(source, root=root)
            if each.at < through and each.kind != REVISIT
        )
        tried = _by_feed(attempts(source, until=through, root=root))
        for feed, lines in sorted(tried.items()):
            name = f"{source}/{feed}"
            if any(each.capturer in OURS for each in lines) and not feed.startswith(
                UNNAMED
            ):
                evidence[name], found = _feed(
                    name, held.get(feed, []), lines, explained, start, before.get(name)
                )
                differences += found
    cutover.write_evidence({**before, **evidence}, root)
    return Compared(
        start,
        through,
        evidence,
        tuple(sorted(differences, key=lambda each: (each.feed, each.at, each.side))),
    )
