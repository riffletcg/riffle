"""The move from the earlier system: readers first, then collectors, one at a time.

While the earlier system still collects, the platform reads in the exchanges it records
and builds from them beside it. Each reader of the earlier system (each of the owner's
daily commands, the website's data, and the notes sync) moves to the platform's builds
when every feed of every dataset it reads is at parity and the command that replaces it
exists. A source's collector moves after every reader of what it feeds has moved and
every feed of it has replayed the earlier collector's exchanges with no difference left
unexplained. That move is one step: the source goes on the earlier system's skip list
and the platform's collector for it is installed, outside each of its feeds' publish
windows, so no source is asked twice. The way back is the same step undone, and the gap
it leaves in the earlier store is recorded.

    parity(evidence, now)
        what a feed waits on before it is at parity
    waiting(reader, ...)
        what a reader's move waits on
    blocking(source, ...)
        what a collector's move waits on
    read(root) / write(moved, root)
        which readers and collectors have moved, and when
    evidence(root) / write_evidence(evidence, root)
        each feed's evidence toward parity
    move_reader / move_collector / back
    collecting(table, moved)
        the jobs to install: no collector for a source not moved

Nothing here asks a source: the evidence is what the shadow's comparison
(``comparison``) and each provider's offline replay wrote.
"""

import json
import math
import re
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

import riffle.build as build
from riffle.common import files, times
from riffle.common.errors import RiffleError
from riffle.jobs.table import Table
from riffle.sources import cadence, lateness

FLOOR = timedelta(days=14)
"""How long a feed goes with no unexplained difference before it can be at parity."""
LEAST = 3
"""The fewest clean publishes a feed is at parity on, however rarely it publishes."""
RESTART = timedelta(hours=1)
"""The longest a collector's move pauses it, kept clear of a publish on either side."""
EVIDENCE, MOVED = "evidence.json", "moved.json"
COLLECTOR = "collect-{source}"


@dataclass(frozen=True)
class Reader:
    """A reader of the earlier system: its command, and what it reads.

    It also names the command that replaces it.
    """

    name: str
    command: str
    datasets: tuple[str, ...]
    arguments: str = ""
    """What the replacing command is given to do what the reader did."""

    @property
    def replaced_by(self) -> str:
        """Return the command, with what it is given, that does what the reader did."""
        return f"{self.command} {self.arguments}".strip()


LISTS = ("search", "catalog", "private")
READERS = (
    Reader("riffle legal", "riffle analysis run", LISTS, "legality"),
    Reader("riffle decks", "riffle lists show", LISTS),
    Reader("riffle own", "riffle analysis run", LISTS, "ownership"),
    Reader("riffle price", "riffle analysis run", (*LISTS, "market"), "pricing"),
    Reader("riffle prices log", "riffle analysis run", (*LISTS, "market"), "pricing"),
    Reader("riffle compare", "riffle analysis run", LISTS, "distance"),
    Reader("riffle similar", "riffle analysis run", LISTS, "similarity"),
    Reader("riffle export", "riffle lists write", LISTS),
    Reader("riffle card", "riffle notes write", (*LISTS, "market")),
    Reader("riffle sync", "riffle notes write", (*LISTS, "market")),
    Reader(
        "riffle meta cards",
        "riffle analysis run",
        ("search", "catalog", "metagame"),
        "metagame",
    ),
    Reader("riffle meta decks", "riffle lists show", ("search", "catalog", "metagame")),
    Reader("riffle meta show", "riffle lists show", ("search", "catalog", "metagame")),
    Reader(
        "the website's data",
        "riffle release publish",
        ("catalog", "market", "metagame", "search"),
    ),
)
"""Every reader of the earlier system, and what replaces it."""
DATASETS = tuple(sorted({dataset for each in READERS for dataset in each.datasets}))
"""Every dataset a reader reads."""


class NotYet(RiffleError):
    """A move asked for before what it waits on is done."""


@dataclass(frozen=True)
class Evidence:
    """What the shadow and the offline replay found for one feed.

    Attributes:
        feed: The feed, as ``source/feed``.
        started: When the shadow began comparing it.
        published: When each publish of the feed was made, oldest first, to learn its
            cadence from.
        clean: When each publish that the platform built the same as the earlier system
            was made.
        differences: When each difference no one has explained was found.
        seen: Every outcome the shadow or the replay has seen for the feed.
        logged: Every outcome the earlier system's attempt log shows for it in the last
            year.
        replayed: Whether its provider's offline replay ended with no difference
            unexplained.
    """

    feed: str
    started: datetime
    published: tuple[datetime, ...] = ()
    clean: tuple[datetime, ...] = ()
    differences: tuple[datetime, ...] = ()
    seen: frozenset[str] = frozenset()
    logged: frozenset[str] = frozenset()
    replayed: bool = False

    @property
    def source(self) -> str:
        """Return the source the feed belongs to."""
        return self.feed.split("/", 1)[0]


@dataclass
class Moved:
    """Which readers and collectors have moved, when, and the gaps the way back left."""

    readers: dict[str, datetime] = field(default_factory=dict)
    collectors: dict[str, datetime] = field(default_factory=dict)
    gaps: list[dict[str, Any]] = field(default_factory=list)


def parity(evidence: Evidence, now: datetime) -> list[str]:
    """Return what a feed waits on before it is at parity; nothing when it is.

    A feed is at parity when 14 days have passed since its count began, which is when
    the shadow started or its last unexplained difference was found; when it has as many
    clean publishes since then as it makes in 14 days at the cadence learned from its
    own publishes, and never fewer than three; and when every outcome the earlier
    attempt log shows for it has been seen by the shadow or the replay.
    """
    since = max((evidence.started, *evidence.differences))
    waits = []
    if now - since < FLOOR:
        waits.append(
            f"{evidence.feed}: 14 days have not passed since {times.stamp(since)}"
        )
    usual = lateness.usual(evidence.published)
    needed = max(LEAST, math.ceil(FLOOR / usual)) if usual else LEAST
    clean = sum(1 for each in evidence.clean if each > since)
    if clean < needed:
        waits.append(
            f"{evidence.feed}: {clean} clean publishes of the {needed} it needs"
        )
    unseen = sorted(evidence.logged - evidence.seen)
    if unseen:
        waits.append(
            f"{evidence.feed}: the outcomes {', '.join(unseen)} have not been seen"
        )
    return waits


def feeds(datasets: Iterable[str], root: Path | None = None) -> dict[str, set[str]]:
    """Return the feeds each dataset's current build read, as ``source/feed``.

    A build reads every input for all its datasets, so each of a build's feeds is taken
    to feed each of its datasets: a reader then waits on more feeds than it may need,
    never fewer.
    """
    found = {}
    for dataset in datasets:
        which = build.current(dataset, root=root)
        inputs = build.manifest(which, root=root)["inputs"] if which else []
        found[dataset] = {f"{each['source']}/{each['feed']}" for each in inputs}
    return found


def _waits(
    feeds_read: Iterable[str], evidence: Mapping[str, Evidence], now: datetime
) -> list[str]:
    waits = []
    for feed in sorted(feeds_read):
        held = evidence.get(feed)
        waits += (
            [f"{feed}: the shadow has no evidence for it"]
            if held is None
            else parity(held, now)
        )
    return waits


def waiting(
    reader: Reader,
    fed: Mapping[str, set[str]],
    evidence: Mapping[str, Evidence],
    commands: set[str],
    now: datetime,
) -> list[str]:
    """Return what a reader's move waits on; nothing when it can move.

    Args:
        reader: The reader.
        fed: Each dataset's feeds, as ``feeds`` returns them.
        evidence: Each feed's evidence, by feed.
        commands: Every command the platform has, as typed.
        now: The time.
    """
    waits = (
        [] if reader.command in commands else [f"{reader.command} does not exist yet"]
    )
    unbuilt = [dataset for dataset in reader.datasets if not fed.get(dataset)]
    waits += [f"the {dataset} dataset has not been built" for dataset in unbuilt]
    return waits + _waits(
        set().union(*(fed.get(dataset, set()) for dataset in reader.datasets)),
        evidence,
        now,
    )


def blocking(
    source: str,
    moved: Moved,
    fed: Mapping[str, set[str]],
    evidence: Mapping[str, Evidence],
    readers: Sequence[Reader] = READERS,
) -> list[str]:
    """Return what a source's collector move waits on; nothing when it can move.

    Every reader of a dataset the source feeds must have moved, and every feed of the
    source the shadow holds must have passed its offline replay.
    """
    datasets = {
        dataset
        for dataset, held in fed.items()
        if any(f.startswith(f"{source}/") for f in held)
    }
    waits = [
        f"{reader.name} reads {', '.join(sorted(datasets & set(reader.datasets)))} and "
        "has not moved"
        for reader in readers
        if datasets & set(reader.datasets) and reader.name not in moved.readers
    ]
    mine = sorted(
        (each for each in evidence.values() if each.source == source),
        key=lambda each: each.feed,
    )
    waits += [] if mine else [f"the shadow has no evidence for any feed of {source}"]
    return waits + [
        f"{each.feed}: its offline replay has not passed"
        for each in mine
        if not each.replayed
    ]


def publishing(
    source: str, evidence: Mapping[str, Evidence], now: datetime
) -> list[str]:
    """Return a source's feeds publishing too soon for its collector to restart now."""
    near = []
    for each in evidence.values():
        expected = cadence.expected(each.published) if each.source == source else None
        if expected is not None:
            opens = expected - cadence.lead(each.published, now) - RESTART
            if opens <= now <= expected + RESTART:
                near.append(
                    f"{each.feed}: a publish is expected at {times.stamp(expected)}"
                )
    return near


def read(root: Path | None = None) -> Moved | None:
    """Return what has moved; None when no move has begun.

    Then every collector is the platform's.
    """
    path = files.layout(root).cutover / MOVED
    if not path.is_file():
        return None
    held = json.loads(path.read_text(encoding="utf-8"))
    return Moved(
        {name: times.parse(at) for name, at in held["readers"].items()},
        {name: times.parse(at) for name, at in held["collectors"].items()},
        held["gaps"],
    )


def write(moved: Moved, root: Path | None = None) -> None:
    """Keep what has moved."""
    held = {
        "readers": {
            name: times.stamp(at) for name, at in sorted(moved.readers.items())
        },
        "collectors": {
            name: times.stamp(at) for name, at in sorted(moved.collectors.items())
        },
        "gaps": moved.gaps,
    }
    files.atomic_write(
        files.layout(root).cutover / MOVED, json.dumps(held, indent=1).encode() + b"\n"
    )


def plain(held: Evidence) -> dict[str, Any]:
    """Return a feed's evidence as it is kept.

    Times are stamps, oldest first, and outcomes are sorted.
    """
    return {
        "feed": held.feed,
        "started": times.stamp(held.started),
        "published": [times.stamp(at) for at in sorted(held.published)],
        "clean": [times.stamp(at) for at in sorted(held.clean)],
        "differences": [times.stamp(at) for at in sorted(held.differences)],
        "seen": sorted(held.seen),
        "logged": sorted(held.logged),
        "replayed": held.replayed,
    }


def write_evidence(evidence: Mapping[str, Evidence], root: Path | None = None) -> None:
    """Keep each feed's evidence, in the order of its feeds.

    The same evidence is then the same bytes.
    """
    held = [plain(evidence[feed]) for feed in sorted(evidence)]
    files.atomic_write(
        files.layout(root).cutover / EVIDENCE,
        json.dumps(held, indent=1).encode() + b"\n",
    )


def evidence(root: Path | None = None) -> dict[str, Evidence]:
    """Return each feed's evidence as the shadow wrote it; none before it begins."""
    path = files.layout(root).cutover / EVIDENCE
    held = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else []
    return {
        each["feed"]: Evidence(
            each["feed"],
            times.parse(each["started"]),
            tuple(times.parse(at) for at in each.get("published", [])),
            tuple(times.parse(at) for at in each.get("clean", [])),
            tuple(times.parse(at) for at in each.get("differences", [])),
            frozenset(each.get("seen", [])),
            frozenset(each.get("logged", [])),
            bool(each.get("replayed", False)),
        )
        for each in held
    }


def collecting(table: Table, moved: Moved | None) -> Table:
    """Return the jobs to install.

    While a move is under way, leave out the collector of each source not yet moved.
    """
    if moved is None:
        return table
    held = {COLLECTOR.format(source=source) for source in moved.collectors}
    return Table(
        table.path,
        {
            name: job
            for name, job in table.jobs.items()
            if not name.startswith("collect-") or name in held
        },
    )


def skip(config: Path, source: str, *, on: bool) -> None:
    """Put a source on the earlier system's skip list, or take it off.

    Leave the rest of its file as it is.
    """
    text = files.read_text(config) or ""
    listed = list((files.read_toml(config) or {}).get("skip", []))
    wanted = (
        sorted({*listed, source}) if on else [each for each in listed if each != source]
    )
    line = "skip = [" + ", ".join(json.dumps(each) for each in wanted) + "]"
    pattern = re.compile(r"^skip\s*=\s*\[[^\]]*\]", re.MULTILINE)
    text = (
        pattern.sub(line, text, count=1) if pattern.search(text) else f"{line}\n{text}"
    )
    files.atomic_write(config, text.encode())


def move_reader(
    reader: Reader,
    fed: Mapping[str, set[str]],
    evidence: Mapping[str, Evidence],
    commands: set[str],
    now: datetime,
    root: Path | None = None,
) -> Moved:
    """Record that a reader has moved to the platform's builds.

    Raises:
        NotYet: It still waits on something, which the error names.
    """
    waits = waiting(reader, fed, evidence, commands, now)
    if waits:
        raise NotYet(f"{reader.name} cannot move yet: " + "; ".join(waits))
    moved = read(root) or Moved()
    moved.readers[reader.name] = now
    write(moved, root)
    return moved


def move_collector(
    source: str,
    fed: Mapping[str, set[str]],
    evidence: Mapping[str, Evidence],
    config: Path,
    install: Callable[[Moved], object],
    now: datetime,
    root: Path | None = None,
) -> Moved:
    """Move a source's collector: the earlier one skipped and the platform's installed.

    Both happen as one step.

    Args:
        source: The source.
        fed: Each dataset's feeds.
        evidence: Each feed's evidence.
        config: The earlier system's configuration file, which holds its skip list.
        install: Installs the platform's jobs for what has moved.
        now: The time.
        root: The data directory.

    Raises:
        NotYet: A reader of what it feeds has not moved, a replay has not passed, or a
            publish is near.
    """
    moved = read(root) or Moved()
    waits = blocking(source, moved, fed, evidence) + publishing(source, evidence, now)
    if waits:
        raise NotYet(f"{source}'s collector cannot move yet: " + "; ".join(waits))
    return _step(
        source,
        moved,
        config,
        install,
        root,
        lambda: moved.collectors.update({source: now}),
    )


def back(
    source: str,
    config: Path,
    install: Callable[[Moved], object],
    now: datetime,
    root: Path | None = None,
) -> Moved:
    """Hand a source back to the earlier collector.

    Record the gap it leaves in the earlier store.

    Raises:
        NotYet: The source's collector has not moved.
    """
    moved = read(root) or Moved()
    if source not in moved.collectors:
        raise NotYet(f"{source}'s collector has not moved, so there is nothing to undo")

    def undo() -> None:
        since = moved.collectors.pop(source)
        moved.gaps.append(
            {"source": source, "from": times.stamp(since), "to": times.stamp(now)}
        )

    return _step(source, moved, config, install, root, undo, on=False)


def _step(
    source: str,
    moved: Moved,
    config: Path,
    install: Callable[[Moved], object],
    root: Path | None,
    change: Callable[[], None],
    *,
    on: bool = True,
) -> Moved:
    """Change the skip list and the installed collectors together, or neither."""
    before = config.read_bytes() if config.is_file() else None
    skip(config, source, on=on)
    change()
    try:
        install(moved)
    except Exception:
        if before is None:
            config.unlink()
        else:
            files.atomic_write(config, before)
        raise
    write(moved, root)
    return moved
