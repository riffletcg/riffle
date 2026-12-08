"""How the machine stands: what is late, failed, or paused, read from files alone.

The status reads the job log, the attempt logs, the collectors' state, the backups' and
drills' own records, and the build manifests. It asks no scheduler and runs no other
part of Riffle, so it still answers when one of them is what is broken.

A feed is late by its own record: the time since its last publish against the longest
gap of its last month, times the margin it has earned. A job is late by the table: more
than its timer's interval and its time limit since it last started, or, for a job that
follows others, a request that has waited longer than its time limit. A job whose mark
is still there with no run behind it was killed mid-run, and is named as that.
"""

import os
import shutil
from collections.abc import Sequence
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

from riffle.captures import places, second
from riffle.common import files, times
from riffle.common.errors import RiffleError
from riffle.common.files import Layout
from riffle.jobs import backup, kept, log, running
from riffle.jobs import second as reading
from riffle.jobs.log import Run
from riffle.jobs.settings import Settings
from riffle.jobs.table import Job, Table
from riffle.sources import lateness

DAY = timedelta(days=1)
LONG = DAY
"""A wait a source asked for that is longer than this is worth a person's look."""
LATE, FAILED, KILLED, NEVER, RUNNING, FINE = (
    "late",
    "failed",
    "killed",
    "never ran",
    "running",
    "ok",
)


@dataclass(frozen=True)
class Feed:
    """A feed that is late or failing, or would be judged if it were."""

    source: str
    feed: str
    last: datetime | None
    """Its last publish."""
    late: bool
    usual: timedelta | None
    """The gap it usually leaves; None until it has taught one."""
    failing: bool
    outcome: str
    """What its last attempt came to."""


@dataclass(frozen=True)
class Wait:
    """A wait a source asked for that is still to come."""

    source: str
    feed: str
    """Empty when the whole source waits."""
    until: datetime
    long: bool


@dataclass(frozen=True)
class Timer:
    """One job of the table, and how its last run went."""

    job: str
    state: str
    last: Run | None
    why: str = ""


@dataclass
class Status:
    """Everything the status says."""

    at: datetime
    feeds: list[Feed] = field(default_factory=list)
    """Every feed that has taught its cadence or is failing."""
    waits: list[Wait] = field(default_factory=list)
    captures: dict[str, int] = field(default_factory=dict)
    jobs: list[Timer] = field(default_factory=list)
    copies: list[backup.Standing] = field(default_factory=list)
    read_back: dict[str, Any] = field(default_factory=dict)
    second: dict[str, Any] | None = None
    build: dict[str, Any] | None = None
    disk: dict[str, int] = field(default_factory=dict)
    problems: list[str] = field(default_factory=list)
    """What is late, failed, killed, or unprotected too long, a sentence each."""


def _alive(pid: object) -> bool:
    """Say whether a process of that id exists; one of another account counts."""
    if not isinstance(pid, int):
        return False
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def _timer(layout: Layout, job: Job, last: Run | None, now: datetime) -> Timer:
    mark = files.read_json(log.mark(layout, job.name))
    if mark is not None:
        began = times.parse(mark["started"])
        if _alive(mark.get("pid")):
            return Timer(job.name, RUNNING, last, f"running since {times.stamp(began)}")
        killed = Run(job.name, began, None, log.KILLED)
        return Timer(
            job.name,
            KILLED,
            killed,
            f"killed mid-run: started {times.stamp(began)}, and left no line",
        )
    asked = running.requests(layout, job.name)
    waiting = (
        [path.stat().st_mtime for path in asked.iterdir()] if asked.is_dir() else []
    )
    if waiting and now.timestamp() - min(waiting) > job.timeout.total_seconds():
        return Timer(
            job.name,
            LATE,
            last,
            "a run asked for has waited longer than its time limit",
        )
    if last is None:
        return Timer(job.name, NEVER if job.period else FINE, last)
    if job.period and now - last.started > job.period + job.timeout:
        return Timer(job.name, LATE, last, f"last started {times.stamp(last.started)}")
    if last.failed:
        how = (
            "passed its time limit"
            if last.outcome == log.TIMEOUT
            else f"ended {last.outcome}"
        )
        return Timer(
            job.name, FAILED, last, f"{how}: {last.last}" if last.last else how
        )
    return Timer(job.name, FINE, last)


def _jobs(layout: Layout, table: Table, now: datetime) -> list[Timer]:
    last: dict[str, Run] = {}
    for run in log.read(layout, newest_first=True):
        # A run that found the lock held says nothing of how the job is doing.
        if run.outcome != log.LOCKED and run.job in table.jobs:
            last.setdefault(run.job, run)
        if len(last) == len(table.jobs):
            break
    return [_timer(layout, job, last.get(job.name), now) for job in table.jobs.values()]


def _feeds(found: Sequence[kept.Feed], now: datetime) -> list[Feed]:
    said = []
    for feed in found:
        made = feed.made
        verdict = lateness.is_late(made, now)
        if verdict is not None or feed.failing:
            said.append(
                Feed(
                    source=feed.source,
                    feed=feed.name,
                    last=made[-1] if made else None,
                    late=verdict is not None and verdict.late,
                    usual=None if verdict is None else verdict.usual,
                    failing=feed.failing,
                    outcome=feed.attempts[-1].outcome if feed.attempts else "",
                )
            )
    return said


def _waits(layout: Layout, now: datetime) -> list[Wait]:
    found = []
    state = layout.root / "state"
    for source in (
        sorted(path.name for path in state.iterdir()) if state.is_dir() else []
    ):
        feeds, whole = second.paused(layout, source, now)
        if whole:
            found.append(Wait(source, "", whole, whole - now > LONG))
        found += [
            Wait(source, feed, until, until - now > LONG)
            for feed, until in sorted(feeds.items())
        ]
    return found


def _counts(
    found: Sequence[kept.Feed], layout: Layout, now: datetime
) -> dict[str, int]:
    at = [capture.at for feed in found for capture in feed.captures]
    today = now.replace(hour=0, minute=0, second=0, microsecond=0)
    held = [
        path
        for store in places.stores(layout)
        for path in store.warc.rglob("*")
        if path.is_file()
    ]
    size = sum(path.stat().st_size for path in held)
    return {
        "today": sum(when >= today for when in at),
        "yesterday": sum(today - DAY <= when < today for when in at),
        "thirty_days": sum(when >= today - 30 * DAY for when in at),
        "all": len(at),
        "bytes": size,
    }


def _build(layout: Layout) -> dict[str, Any] | None:
    """Return what the newest kept build's manifest says of itself.

    Return None when there is none to read.
    """
    if not layout.builds.is_dir():
        return None
    try:
        # Reading a manifest brings in the whole of the build's tools, so only when
        # asked.
        import riffle.build as build

        kept = build.builds(root=layout.root)
        held = build.manifest(kept[-1], root=layout.root) if kept else None
    except (RiffleError, ImportError, OSError):
        return None
    return held and {
        "build": held.get("build_id"),
        "made": held.get("created"),
        "code": held.get("code"),
    }


def _backlog(table: Table) -> timedelta:
    """Return how long a capture may wait for its copies.

    That is the longest any backup's own timer leaves.
    """
    spans = [
        job.period
        for job in table.jobs.values()
        if job.command[:3] == ("riffle", "jobs", "backup")
        and "--read" not in job.command
        and job.period
    ]
    return max(spans, default=DAY)


def status(
    table: Table,
    settings: Settings,
    *,
    root: Path | None = None,
    now: datetime | None = None,
) -> Status:
    """Read how the machine stands.

    Args:
        table: The table of jobs.
        settings: This machine's settings, for the copies it names.
        root: The data directory; the one in use when not given.
        now: The time; the clock's when not given.
    """
    now = now or times.now()
    layout = files.layout(root)
    found = kept.feeds(layout)
    said = Status(
        at=now,
        feeds=_feeds(found, now),
        waits=_waits(layout, now),
        captures=_counts(found, layout, now),
        jobs=_jobs(layout, table, now),
        copies=backup.standing(settings, layout),
        read_back=files.read_json(layout.jobs / "backup" / "read.json", {}),
        second=reading.last(layout),
        build=_build(layout),
    )
    if layout.root.exists():
        usage = shutil.disk_usage(layout.root)
        said.disk = {"total": usage.total, "free": usage.free}
    said.problems += _waiting(said) + _behind(said, _backlog(table))
    return said


def _waiting(said: Status) -> list[str]:
    """Return feeds late, failing, or long paused, and the jobs that are not well."""
    problems = []
    for feed in said.feeds:
        if feed.late:
            since = (
                ""
                if feed.last is None
                else f": its last publish was made {times.stamp(feed.last)}"
            )
            problems.append(f"{feed.source} {feed.feed} is late{since}")
        if feed.failing:
            problems.append(
                f"{feed.source} {feed.feed} is failing: its last attempt was "
                f"{feed.outcome}"
            )
    for wait in said.waits:
        if wait.long:
            who = f"{wait.source} {wait.feed}".strip()
            problems.append(
                f"{who} waits until {times.stamp(wait.until)}, more than a day away"
            )
    unwell = (LATE, FAILED, KILLED, NEVER)
    return problems + [
        f"the job {timer.job}: {timer.why or timer.state}"
        for timer in said.jobs
        if timer.state in unwell
    ]


def _behind(said: Status, backlog: timedelta) -> list[str]:
    """Return the copies that are behind or failed their drill.

    Also return what the second capture has stuck.
    """
    problems = []
    for copy in said.copies:
        if copy.oldest is not None and said.at - copy.oldest > backlog:
            oldest = times.stamp(copy.oldest)
            problems.append(
                f"the copy {copy.copy} lacks {copy.waiting:,} captures, the oldest "
                f"from {oldest}"
            )
        if copy.drilled.get("wrong"):
            problems.append(f"the last restore drill of {copy.copy} did not read back")
    if said.second:
        stuck = said.second.get("stuck", [])
        problems += [
            f"second capture: {what} has waited more than two days" for what in stuck
        ]
    return problems


def _ago(at: datetime | None, now: datetime) -> str:
    if at is None:
        return "never"
    minutes = int((now - at).total_seconds() // 60)
    if minutes < 120:
        return f"{minutes} min ago"
    return (
        f"{minutes // 60} h ago"
        if minutes < 2 * 24 * 60
        else f"{minutes // (24 * 60)} days ago"
    )


def lines(said: Status) -> list[str]:
    """Write the status for a person, a line each."""
    now = said.at
    late = [feed for feed in said.feeds if feed.late]
    failing = [feed for feed in said.feeds if feed.failing]
    counted = f"{len(late)} late, {len(failing)} failing, {len(said.waits)} paused"
    out = [f"feeds: {len(said.feeds)} judged, {counted}"]
    out += [
        f"  paused: {wait.source} {wait.feed}".rstrip()
        + f" until {times.stamp(wait.until)}"
        for wait in said.waits
    ]
    counts = said.captures
    out.append(
        f"captures: {counts.get('today', 0):,} today, {counts.get('yesterday', 0):,} "
        f"yesterday, {counts.get('thirty_days', 0):,} in 30 days, "
        f"{counts.get('bytes', 0):,} bytes of records"
    )
    out.append("jobs:")
    for timer in said.jobs:
        last = timer.last
        ran = "" if last is None else f" ({last.outcome} {_ago(last.started, now)})"
        out.append(f"  {timer.job}: {timer.state}{ran}")
    for copy in said.copies:
        drilled = copy.drilled.get("at")
        out.append(
            f"copy {copy.copy}: taken {_ago(copy.at, now)}, lacks {copy.waiting:,} "
            "captures, drilled "
            f"{'never' if drilled is None else _ago(times.parse(drilled), now)}"
        )
    if not said.copies:
        out.append("copies: none are named in the settings")
    if said.second:
        held = said.second
        out.append(
            f"second capture: read {_ago(times.parse(held['at']), now)}; "
            f"{held['imported']} imported, {len(held['differ'])} differ, "
            f"{len(held['lost'])} lost, {len(held['waiting'])} waiting"
        )
    if said.build:
        out.append(f"build: {said.build.get('build')}, made {said.build.get('made')}")
    if said.disk:
        out.append(f"disk: {said.disk['free']:,} bytes free of {said.disk['total']:,}")
    return out + [f"problem: {problem}" for problem in said.problems]
