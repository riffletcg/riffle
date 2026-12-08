"""The heartbeat: what this machine tells the outside about itself, and when.

It is written every quarter of an hour and after each collector's run. It says, for each
feed the second capture covers, when this machine last asked it and by when it has
missed it; the second capture reads it and acts only on a miss. The file is kept in the
data directory and, where the settings name a remote, copied there with rclone.

A heartbeat also says whether the collectors are in fact asking: whether the newest
attempt on record is younger than the shortest gap any feed usually leaves between
publishes, times that feed's margin. Until a feed has taught that, the collectors' own
timer and time limit stand in. The job that writes the heartbeat fails when they are
not, so its check on the hosted monitor is pinged as well only while they are: a machine
whose timers fire while its collectors do nothing raises the alarm, as one that is off
does.
"""

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

import riffle.captures as captures
from riffle.captures.second import Cover
from riffle.common import files, times
from riffle.common.files import Layout
from riffle.jobs import kept, tools
from riffle.jobs.settings import Settings
from riffle.jobs.table import Job, Table
from riffle.jobs.tools import Runner
from riffle.sources import lateness
from riffle.sources.definition import Definition
from riffle.sources.http import user_agent

VERSION = 1
JOB = "heartbeat"
COLLECT = ("riffle", "captures", "collect")
EVERY = timedelta(minutes=5)
BEAT = timedelta(minutes=15)


@dataclass(frozen=True)
class Beat:
    """What one heartbeat came to."""

    path: Path
    feeds: int
    uploaded: bool
    alive: bool
    """Whether the collectors were found asking."""
    age: timedelta | None
    """How old the newest attempt on record is; None when there is none."""
    allowed: timedelta
    """How old it may be while the collectors still count as asking."""


def path(layout: Layout) -> Path:
    """Return where the heartbeat is kept on this machine."""
    return layout.jobs / "heartbeat.json"


def collectors(table: Table) -> dict[str, Job]:
    """Return the table's collectors that run on their own timer, by their source."""
    return {
        job.command[3]: job
        for job in table.jobs.values()
        if job.command[:3] == COLLECT and len(job.command) > 3 and job.every
    }


def collector(table: Table, source: str) -> timedelta:
    """Return how far apart a source's collector is started, by the table."""
    job = collectors(table).get(source)
    return (job.every if job else None) or EVERY


def compose(
    definitions: Mapping[str, Definition],
    covered: Mapping[str, Sequence[Cover]],
    table: Table,
    *,
    root: Path | None = None,
    now: datetime,
) -> dict[str, Any]:
    """Build the heartbeat: every covered feed of every source, as it stands now."""
    beat = (table.jobs[JOB].period if JOB in table.jobs else None) or BEAT
    feeds = [
        stands.entry()
        for source, rules in sorted(covered.items())
        if rules and source in definitions
        for stands in captures.standing(
            definitions[source],
            rules,
            root=root,
            now=now,
            every=collector(table, source),
            beat=beat,
        )
    ]
    return {
        "version": VERSION,
        "written": times.stamp(now),
        "user_agent": user_agent(),
        "feeds": feeds,
    }


def allowed(layout: Layout, table: Table, now: datetime) -> timedelta:
    """Return how old the newest attempt may be with the collectors still asking."""
    learned = [
        verdict.usual * verdict.margin
        for feed in kept.feeds(layout)
        if (verdict := lateness.is_late(feed.made, now)) is not None
    ]
    timers = [
        job.every + job.timeout
        for job in table.jobs.values()
        if job.command[:3] == COLLECT and job.every
    ]
    return min(learned, default=min(timers, default=EVERY))


def beat(
    definitions: Mapping[str, Definition],
    covered: Mapping[str, Sequence[Cover]],
    table: Table,
    settings: Settings,
    *,
    root: Path | None = None,
    now: datetime | None = None,
    runner: Runner = tools.run,
) -> Beat:
    """Write the heartbeat, copy it to its remote, and say if the collectors are asking.

    Raises:
        Failed: The copy to the remote failed.
    """
    now = now or times.now()
    layout = files.layout(root)
    held = compose(definitions, covered, table, root=root, now=now)
    files.write_json(path(layout), held)
    if settings.heartbeat_remote:
        tools.must(
            runner,
            [*rclone(settings), "copyto", str(path(layout)), settings.heartbeat_remote],
        )
    newest = kept.newest_attempt(layout)
    age = None if newest is None else now - newest
    most = allowed(layout, table, now)
    alive = age is not None and age <= most
    return Beat(
        path(layout),
        len(held["feeds"]),
        bool(settings.heartbeat_remote),
        alive,
        age,
        most,
    )


def rclone(settings: Settings) -> list[str]:
    """Return rclone's first words, naming the remotes file if the settings give one."""
    return [
        "rclone",
        *(["--config", str(settings.rclone_config)] if settings.rclone_config else []),
    ]
