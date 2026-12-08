"""What Riffle has kept, at a glance: `riffle status`.

Each source's last days as a strip, one cell a day by the source's own clock, read from
what `riffle check` reads (riffle.ops.checks), and MTGO's events by their dates: it asks
nothing of any source and keeps nothing. A cell's height is what was kept that day
against the busiest day the row shows, in the braille dots the progress bars fill bottom
up: ⣀ ⣤ ⣶ ⣿. A day with nothing kept, between days that had some, is ✗: a gap. A day
with none after the row's last is · (not yet: a source's day may not be published, and
riffle check judges one that's late), and the days before its first are blank.

Shape carries every meaning and color only repeats it, in the progress bars' purple: one
color for one kind of thing, so a strip reads in a log, without color, and for every
kind of color vision. Under the strips: the MTGO backlog by month; the scheduled jobs,
and what their logs say (riffle.ops.joblogs): the sync failing run after run, the steps
that failed in the last 24 hours, the days a job started too few runs; the store's size,
the disk's free space and the days it leaves; and the newest backup, from the backup
job's log when the config names one (backup_log), else whether Time Machine has a
destination.

``gather`` reads all of it as data, which ``lines`` writes as riffle status prints it,
and ``scheduled`` reads what one job's scheduler and log say, for riffle schedule show.
The platform's ``riffle jobs status`` replaces this module as ``riffle cutover`` moves
each source.
"""

import math
import os
import re
import shutil
import subprocess
from collections import Counter
from collections.abc import Callable
from contextlib import suppress
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from typing import Any

import typer

import riffle.ingest.mtgo.storage as ingest_mtgo_storage
import riffle.ingest.mtgo.trickle as ingest_mtgo_trickle
from riffle import config, progress, times
from riffle.common.words import count
from riffle.ops import checks, disk, joblogs, schedule
from riffle.runs import zstd
from riffle.watch import watching

# A day's share of the row's busiest day shown, in quarters.
LEVELS = "⣀⣤⣶⣿"
GAP, YET, BEFORE = "✗", "·", " "
# #A855F7, the progress bars' middle stop: one purple for the whole command line.
PURPLE = progress.GRADIENT[1]
# A strip's days unless asked for more or fewer: two weeks.
DAYS = 14
# MTGO's owed months named before the rest are summed.
MONTHS_SHOWN = 3
# GoatBots' and Scryfall's checks name a day's file a day; their rows count files.
FILES = {"day": "file"}
CAN_T_READ = (OSError, ValueError, KeyError, TypeError, zstd.ZstdError)
# A backup job's log line: "<UTC time> <step> ok".
BACKUP = re.compile(r"^(\S+) (\S+) (ok|failed)$")
DAY = timedelta(days=1)
# Days of disk left past which the count says nothing.
YEAR = 365


@dataclass
class Row:
    """One strip of riffle status: a source, or one of its own rows, day by day."""

    label: str
    unit: str = "list"
    """What it counts."""
    days: Counter[str] = field(default_factory=Counter)
    """ISO day to how many were kept that day, for every day kept."""
    problems: int = 0
    """How many riffle check finds wrong, for its source."""
    late: bool = False
    """Whether a list is late by its own margin, as riffle check judges it."""
    unreadable: str = ""
    """Why its source couldn't be read."""


@dataclass
class Status:
    """Everything riffle status shows, as data."""

    at: datetime
    days: list[date]
    """The days each strip shows, oldest first."""
    rows: list[Row]
    sections: dict[str, list[str]]
    """What is said under the strips, by label: MTGO, jobs, store, and backups."""

    @property
    def readable(self) -> bool:
        """Say whether every source could be read."""
        return not any(row.unreadable for row in self.rows)


def source_rows(
    found: dict[str, Callable[[], checks.Report]] = checks.CHECKS,
) -> list[Row]:
    """Return a row for each source riffle check reads, or for each of its own rows.

    A source with rows of its own is tcgcsv, with its prices and products; its problems
    and lateness go on the first. A source whose check can't run gets a row saying why.
    """
    out = []
    for name, check in found.items():
        try:
            rep = check()
        except CAN_T_READ as e:
            out.append(Row(name, unreadable=str(e) or type(e).__name__))
        else:
            out += _rows(rep)
    return out


def _rows(rep: checks.Report) -> list[Row]:
    """Return a source's rows from its check, its problems and lateness on the first."""
    out = []
    for n, (row, days) in enumerate(sorted(rep.kept.items()) or [("", Counter[str]())]):
        first = n == 0
        label = f"{rep.source} {row}".strip()
        # tcgcsv's rows count each game's day.
        unit = "game" if row else FILES.get(rep.what, rep.what)
        out.append(
            Row(
                label, unit, days, len(rep.problems) if first else 0, rep.late and first
            )
        )
    return out


def mtgo_row(kept: Callable[[], Counter[str]] = ingest_mtgo_storage.kept_days) -> Row:
    """Return MTGO's events as a row, by the dates in their names."""
    try:
        return Row("MTGO events", "event", kept())
    except OSError as e:
        return Row("MTGO events", "event", unreadable=str(e))


def window(end: date, n: int) -> list[date]:
    """Return the n days to end, oldest first."""
    return [end - timedelta(days=n - 1 - k) for k in range(n)]


def cells(row: Row, days: list[date]) -> list[str]:
    """Return a row's mark for each day.

    A level of LEVELS when something was kept, GAP for none between days kept (the days
    riffle check names), YET for none after its last, and BEFORE before its first.
    """
    kept = sorted(day for day, n in row.days.items() if n)
    gaps = set(checks.missing(row.days))
    most = max((row.days.get(d.isoformat(), 0) for d in days), default=0)
    out = []
    for d in days:
        day, n = d.isoformat(), row.days.get(d.isoformat(), 0)
        if n:
            out.append(LEVELS[math.ceil(len(LEVELS) * n / most) - 1])
        elif day in gaps:
            out.append(GAP)
        elif not kept or day < kept[0]:
            out.append(BEFORE)
        else:
            out.append(YET)
    return out


def _mark(cell: str) -> str:
    """Return a cell as printed: color repeats what its shape says."""
    if cell in LEVELS:
        return typer.style(cell, fg=PURPLE)
    return typer.style(cell, bold=True) if cell == GAP else cell


def strips(rows: list[Row], days: list[date]) -> list[str]:
    """Return the month and day lines, a line for each row, and the legend."""
    width = max(len(row.label) for row in rows) + 2
    months = [" "] * (3 * len(days))
    for k, d in enumerate(days):
        if k == 0 or d.day == 1:
            name = d.strftime("%b")
            months[3 * k : 3 * k + len(name)] = name
    out = [
        " " * width + "".join(months).rstrip(),
        " " * width + "".join(f"{d.day:>2} " for d in days),
    ]
    for row in rows:
        if row.unreadable:
            out.append(f"{row.label:<{width}}unreadable ({row.unreadable})")
        else:
            shown = sum(row.days.get(d.isoformat(), 0) for d in days)
            said = [count(shown, row.unit)]
            said += [f"{row.problems:,} wrong (riffle check)"] if row.problems else []
            said += ["late (riffle check)"] if row.late else []
            strip = "".join(f" {_mark(c)} " for c in cells(row, days))
            out.append(f"{row.label:<{width}}{strip}  {'; '.join(said)}")
    out.append(
        f"  {' '.join(_mark(c) for c in LEVELS)}  kept that day, against the busiest "
        "day its row shows"
    )
    out.append(
        f"  {_mark(GAP)}  none kept, between days that were   {YET}  none yet   blank: "
        "before the first"
    )
    return out


def owed_lines(
    status: Callable[
        [], ingest_mtgo_trickle.TrickleStatus
    ] = ingest_mtgo_trickle.status,
) -> list[str]:
    """Return MTGO's owed events by month, newest first.

    Also return how far back its indexes are read.
    """
    try:
        st = status()
    except OSError as e:
        return [f"unknown ({e})"]
    months = sorted(Counter(o.day[:7] for o in st.owed.values()).items(), reverse=True)
    named = [f"{month} {n:,}" for month, n in months[:MONTHS_SHOWN]]
    if len(months) > MONTHS_SHOWN:
        named.append(f"older {sum(n for _, n in months[MONTHS_SHOWN:]):,}")
    said = [
        f"{len(st.owed):,} events owed" + (f": {', '.join(named)}" if named else "")
    ]
    return said + ([f"indexes read back to {min(st.months)}"] if st.months else [])


def _name(job: schedule.Job) -> str:
    """Return a job's name without the prefix every job's label carries."""
    return job.label.removeprefix(f"{schedule.PREFIX}-")


def installed_jobs(
    status: Callable[[schedule.Job], schedule.Status] = lambda job: schedule.status(
        job=job
    ),
) -> list[tuple[schedule.Job, schedule.Status]]:
    """Return each job installed or loaded, with what its scheduler says of it.

    The jobs are the sync, the MTGO trickle, and each store's watch.

    Raises:
        OSError: The scheduler can't be asked.
    """
    every = [
        schedule.SYNC,
        schedule.TRICKLE,
        *(schedule.watch_job(store) for store in watching.STORES),
    ]
    found = [(job, status(job)) for job in every]
    return [(job, st) for job, st in found if st.installed or st.loaded]


def job_logs(
    jobs: list[schedule.Job],
) -> tuple[dict[schedule.Job, list[joblogs.Run]], list[str]]:
    """Return each job's runs from its log, and what's said of each unreadable log."""
    found: dict[schedule.Job, list[joblogs.Run]] = {}
    unread: list[str] = []
    for job in jobs:
        path = schedule.log_path(job)
        try:
            found[job] = joblogs.read(path)
        except (OSError, UnicodeDecodeError) as e:
            unread.append(f"{path.name}: {unreadable(e)}")
    return found, unread


def unreadable(e: OSError | UnicodeDecodeError) -> str:
    """Say what's wrong with a job's log that can't be read."""
    why = (e.strerror if isinstance(e, OSError) else None) or str(e)
    return f"unreadable ({why}); failures in the last 24 h unknown"


def short_runs(
    logs: dict[schedule.Job, list[joblogs.Run]], today: date, since: date | None = None
) -> list[str]:
    """Say each whole day on which jobs run every few minutes started too few runs.

    The counts come from riffle.ops.joblogs.

    Each line says how many of them did, and the one that started the fewest against
    what it owed. Most at once is the machine asleep; one alone, its runs taking longer
    than its interval.
    """
    every = [job for job in logs if job.interval]
    short: dict[str, list[tuple[float, str, int, int]]] = {}
    for job in every:
        gap = timedelta(seconds=job.interval or 0)
        for day, n, owed in joblogs.short_days(logs[job], gap, today, since):
            short.setdefault(day, []).append((n / owed, _name(job), n, owed))
    out = []
    for day, found in sorted(short.items()):
        _v, name, n, owed = min(found)
        out.append(
            f"{len(found)} of {len(every)} jobs started too few runs on {day},"
            f" the fewest {name}, {n} of {owed}"
        )
    return out


def _sync_failing(runs: list[joblogs.Run]) -> str | None:
    """Say the sync's last run when it failed, until a run exits 0."""
    found = joblogs.failing(runs)
    if found is None:
        return None
    run, n = found
    said = f"the sync's last run failed {times.shown(run.started)}"
    said += f", the {joblogs.nth(n)} in a row" if n > 1 else ""
    return said + (f": {run.last}" if run.last else "")


def _steps_failed(
    logs: dict[schedule.Job, list[joblogs.Run]], now: datetime
) -> list[str]:
    """Say how many steps, of every job, failed in the last 24 hours, and the last."""
    failed = sorted(
        (
            (at, _name(job), what)
            for job, runs in logs.items()
            for at, what in joblogs.failed_since(runs, now - DAY)
        ),
        key=lambda found: found[0],
    )
    if not failed:
        return []
    at, name, what = failed[-1]
    return [
        f"{count(len(failed), 'step')} failed in the last 24 h, the last "
        f"{times.shown(at)} in {name}: {what}"
    ]


def jobs_lines(
    status: Callable[[schedule.Job], schedule.Status] = lambda job: schedule.status(
        job=job
    ),
    now: datetime | None = None,
    days: int = DAYS,
) -> list[str]:
    """Say whether each scheduled job is loaded, and any whose last run didn't exit 0.

    Both come from each job's scheduler.

    The sync's failed run is said from its log until a run passes: launchd's count
    starts again at each reload, so its last exit can be 0 the morning after ten
    failures. Then a line each for the steps that failed in the last 24 hours, each day
    of the last `days` the jobs fired too rarely, and each log that can't be read.
    """
    try:
        installed = installed_jobs(status)
    except OSError as e:
        return [f"unknown ({e})"]
    if not installed:
        return [
            "none installed (riffle schedule set, riffle schedule trickle, riffle "
            "schedule watch)"
        ]
    now = now or times.now()
    logs, unread = job_logs([job for job, _ in installed])
    sync = _sync_failing(logs.get(schedule.SYNC, []))
    said = [f"{sum(st.loaded for _, st in installed)} of {len(installed)} loaded"]
    said += [f"{_name(job)} isn't" for job, st in installed if not st.loaded]
    failed = [sync] if sync else []
    failed += [
        f"{_name(job)}'s last run exited {st.last_exit}"
        for job, st in installed
        if st.loaded
        and st.last_exit not in (None, "0")
        and not str(st.last_exit).startswith("(")
        and not (sync and job == schedule.SYNC)
    ]
    said += failed or ["every last run exited 0"]
    today = now.astimezone(UTC).date()
    return [
        "; ".join(said),
        *_steps_failed(logs, now),
        *short_runs(logs, today, today - timedelta(days=days - 1)),
        *unread,
    ]


def job_warnings(now: datetime) -> tuple[list[str], list[str]]:
    """Say each day of riffle status's the installed jobs started too few runs.

    Also say each unreadable log.
    """
    try:
        installed = [job for job, _ in installed_jobs()]
    except OSError:
        # No scheduler to ask, so no jobs to judge.
        installed = []
    logs, unread = job_logs(installed)
    today = now.astimezone(UTC).date()
    return short_runs(logs, today, today - timedelta(days=DAYS - 1)), unread


@dataclass
class Scheduled:
    """What a job's scheduler and log say of it, as riffle schedule show tells it."""

    job: schedule.Job
    log: Path
    """Its log."""
    status: schedule.Status | None = None
    """What its scheduler says; none when the scheduler can't be asked."""
    unasked: str = ""
    """Why its scheduler can't be asked: a user manager out of reach, say."""
    newest: joblogs.Run | None = None
    """Its newest run in its log."""
    failing: joblogs.Run | None = None
    """Its newest run that says how it ended, if that run failed."""
    in_a_row: int = 0
    """How many runs that say how they ended failed in a row, ending with that one."""
    failed: list[tuple[datetime, str]] = field(default_factory=list)
    """The steps that failed in the last 24 hours: when, and what."""
    unread: str = ""
    """Why its log can't be read."""


def scheduled(job: schedule.Job, now: datetime) -> Scheduled:
    """Read what a job's scheduler and its log say of it at now."""
    found = Scheduled(job, schedule.log_path(job))
    try:
        found.status = schedule.status(job=job)
    except OSError as e:
        found.unasked = str(e)
        return found
    try:
        runs = joblogs.read(found.log)
    except (OSError, UnicodeDecodeError) as e:
        found.unread = unreadable(e)
    else:
        found.newest = runs[-1] if runs else None
        found.failing, found.in_a_row = joblogs.failing(runs) or (None, 0)
        found.failed = joblogs.failed_since(runs, now - DAY)
    return found


def _size(n: float) -> str:
    """Write bytes to read at a glance, in GB past a gigabyte."""
    return f"{n / 1e9:,.1f} GB" if n >= 1e9 else watching.size(int(n))


def store_line(
    root: Path,
    usage: Callable[[Path], Any] = shutil.disk_usage,
    history: Callable[[], list[tuple[datetime, int]]] = disk.history,
    now: Callable[[], datetime] | None = None,
) -> str:
    """Say the store's size and the free space on its disk.

    Also say how many days that leaves at this week's rate.

    The rate is the disk's (riffle.ops.disk), not the store's, since anything on the
    machine fills it. now is the one clock unless given.
    """
    if not root.exists():
        return f"nothing kept yet in {root}"
    try:
        size = sum(
            (Path(folder) / name).lstat().st_size
            for folder, _, names in os.walk(root)
            for name in names
        )
        free = usage(root).free
    except OSError as e:
        return f"unknown ({e})"
    said = f"{_size(size)} in {root}; {_size(free)} free"
    fell = disk.rate(history(), (now or times.now)(), free)
    if fell is None:
        return f"{said}; days left: not enough readings yet"
    if fell <= 0:
        return f"{said}, not falling this week"
    left = free / fell
    if left >= YEAR:
        return f"{said}, over a year at this week's rate"
    warned = (
        f" (the sync warns under {disk.WARN_DAYS})" if left < disk.WARN_DAYS else ""
    )
    return f"{said}, about {left:,.0f} days at this week's rate{warned}"


def _backups(lines: list[str]) -> list[tuple[datetime, str, str]]:
    """Return a backup job's readable log lines: when, the step, and ok or failed."""
    out = []
    for line in lines:
        found = BACKUP.match(line.strip())
        if found:
            with suppress(ValueError):
                out.append((datetime.fromisoformat(found[1]), found[2], found[3]))
    return out


def backup_line(
    run: Callable[..., subprocess.CompletedProcess[str]] = subprocess.run,
    log: Path | None = None,
) -> str:
    """Say when the store was last backed up.

    From the backup job's log when the config names one (backup_log): the newest backup
    that went well and the newest check, or since when it's failed while backup.failed
    stands beside the log. Without one, whether Time Machine has a destination.
    """
    if log is None:
        return _time_machine(run)
    try:
        lines = log.read_text(encoding="utf-8").splitlines() if log.exists() else []
        failed = log.with_name("backup.failed")
        failing = (
            failed.read_text(encoding="utf-8").strip() if failed.exists() else None
        )
    except (OSError, UnicodeDecodeError) as e:
        return f"unknown ({e})"
    found, shown = _backups(lines), config.tilde(log)
    ok = [at for at, step, result in found if (step, result) == ("backup", "ok")]
    if failing is not None:
        since = [
            at
            for at, _, result in found
            if result == "failed" and (not ok or at > ok[-1])
        ]
        said = f"failed since {times.shown(since[0])}" if since else "failed"
        return f"{said}{f': {failing}' if failing else ''} ({shown})"
    if not ok:
        return f"none found at {shown}"
    checked = [at for at, step, result in found if (step, result) == ("check", "ok")]
    said = f"last backup ok {times.shown(ok[-1])}"
    said += f"; last check ok {times.shown(checked[-1])}" if checked else ""
    return f"{said} ({shown})"


def _time_machine(run: Callable[..., subprocess.CompletedProcess[str]]) -> str:
    """Say whether Time Machine has a destination."""
    try:
        got = run(
            ["tmutil", "destinationinfo"],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return "unknown: no Time Machine here to ask"
    if "No destinations configured" in got.stdout + got.stderr:
        return "none: Time Machine has no destination, so the store is on one disk"
    names = re.findall(r"^Name\s*:\s*(.+?)\s*$", got.stdout, re.MULTILINE)
    return (
        f"Time Machine to {', '.join(names)}"
        if names
        else "unknown: tmutil said nothing it could read"
    )


def db_backup_line(folder: Path) -> str:
    """Say when the folder's newest dump was made (riffle.db.backup), and its size.

    Also say how many dumps the folder holds.
    """
    from riffle.db import backup

    found = sorted(
        (at, path)
        for path in folder.glob("*.dump")
        if path.is_file() and (at := backup.made(path))
    )
    if not found:
        return "none yet: riffle db backup makes one, and each sync after it"
    at, newest = found[-1]
    return (
        f"newest {times.shown(at)}, {_size(newest.stat().st_size)}; {len(found)} in "
        f"{config.tilde(folder)}"
    )


def _backup_log() -> Path | None:
    """Return the backup log the config names; none if the config can't be read."""
    try:
        return config.load().backup_log
    except (OSError, ValueError):
        return None


def gather(now: datetime, n: int, root: Path) -> Status:
    """Read all riffle status shows, over the n days to now, for the store at root."""
    days = window(now.date(), n)
    rows = [
        *source_rows(),
        mtgo_row(lambda: ingest_mtgo_storage.kept_days(since=days[0])),
    ]
    jobs = (
        jobs_lines(now=now, days=n)
        if schedule.supported()
        else ["no scheduler on this platform yet"]
    )
    sections = {
        "MTGO": owed_lines(),
        "jobs": jobs,
        "store": [store_line(root, now=lambda: now)],
        "backup": [backup_line(log=_backup_log())],
        "db backup": [db_backup_line(root / "db-backups")],
    }
    return Status(now, days, rows, sections)


def lines(status: Status) -> list[str]:
    """Write riffle status's lines: the strips, then each section under its label."""
    shown = f"the last {len(status.days)} days, each source by its own clock"
    head = f"riffle status · {times.shown(status.at)} · {shown}"
    out = [head, "", *strips(status.rows, status.days), ""]
    width = max(len(row.label) for row in status.rows) + 2
    for label, said in status.sections.items():
        out += [
            f"{label if n == 0 else '':<{width}}{line}" for n, line in enumerate(said)
        ]
    return out
