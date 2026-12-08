"""Define scheduled jobs and shared scheduling types; tell the owner of failed runs."""

import re
import subprocess
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from functools import partial
from pathlib import Path

from riffle import config, times
from riffle.config import data_dir
from riffle.watch import cadence


@dataclass(frozen=True)
class Job:
    """A job the scheduler runs: a riffle command, its log, and when it runs."""

    label: str
    """The scheduler's name for it, unique to the job."""
    args: tuple[str, ...]
    """Riffle's arguments."""
    log: str
    """Its output, in the data folder."""
    interval: int | None = None
    """Seconds between runs; None: at set times of day."""


# Every job's label starts with it: riffle.gg, reversed.
PREFIX = "gg.riffletcg.riffle"
SYNC = Job(f"{PREFIX}-sync", ("sync",), "sync.log")
TRICKLE = Job(f"{PREFIX}-mtgo", ("mtgo", "trickle"), "mtgo-trickle.log", interval=600)
LABEL = SYNC.label
# A Mana Pool list lasts about 30 minutes: six tries.
WATCH_EVERY = int(cadence.EVERY.total_seconds())
_TIME = re.compile(r"^(\d{1,2}):(\d{2})$")

Runner = Callable[[list[str]], subprocess.CompletedProcess[str]]
# Seconds the notice command gets: a run's exit never waits longer on it.
NOTICE_WITHIN = 60


def watch_job(store: str) -> Job:
    """Return the job that runs `riffle watch <store>`."""
    return Job(
        f"{PREFIX}-watch-{store}",
        ("watch", store),
        f"watch-{store}.log",
        interval=WATCH_EVERY,
    )


def _run(
    args: list[str], timeout: float | None = None
) -> subprocess.CompletedProcess[str]:
    """Run a command, capturing its output as text; the caller reads its return code."""
    return subprocess.run(
        args, capture_output=True, text=True, timeout=timeout, check=False
    )


_tell: Runner = partial(_run, timeout=NOTICE_WITHIN)


def log_path(job: Job = SYNC) -> Path:
    """Return the job's log, in the data folder."""
    return data_dir() / job.log


def failing_path(title: str) -> Path:
    """Return the mark a run that failed, and said so, leaves for the runs after it."""
    return data_dir() / "failing" / title.replace(" ", "-")


def ended(
    title: str, code: int, failed: Sequence[str], run: Runner = _tell
) -> str | None:
    """Tell the owner that a scheduled run failed, once for each run of failures.

    The notice is the config's notify command, run with one more word: the run's
    title, its exit code, and the steps that failed. A run that sent one leaves a
    mark, so the failed runs after it send none, and a clean run removes the mark.
    The scheduler plays no part, so launchd's jobs and systemd's are told of alike;
    a run killed outright never gets here and sends nothing.

    Args:
        title: The run's name in its log, such as "riffle watch manapool".
        code: The run's exit code.
        failed: The labels of its failed steps.
        run: Run the notice command.

    Returns:
        Why a notice that was due could not be sent, or None. The next failed
        run tries again.
    """
    mark = failing_path(title)
    try:
        if not code:
            mark.unlink(missing_ok=True)
            return None
        command = config.load().notify
        if not command or mark.exists():
            return None
        steps = f": {', '.join(failed)} failed" if failed else ""
        result = run([*command, f"{title} exited {code}{steps}"])
        if result.returncode != 0:
            return f"{command[0]} exited {result.returncode}: {result.stderr.strip()}"
        mark.parent.mkdir(parents=True, exist_ok=True)
        mark.write_text(
            times.now().isoformat(timespec="seconds") + "\n", encoding="utf-8"
        )
    except (OSError, ValueError, subprocess.SubprocessError) as e:
        return str(e) or type(e).__name__
    return None


def parse_time(text: str) -> tuple[int, int]:
    """Read a 24-hour HH:MM time: '07:00' or '7:00' -> (7, 0).

    Raises:
        ValueError: The time isn't 24-hour HH:MM, such as '7pm', or is out of range,
            such as '25:00'.
    """
    m = _TIME.match(text.strip())
    if not m:
        raise ValueError(f"'{text}' isn't a 24-hour HH:MM time (e.g. 07:00, 19:30)")
    hour, minute = int(m[1]), int(m[2])
    if hour > 23 or minute > 59:
        raise ValueError(f"'{text}' is out of range — hours 00–23, minutes 00–59")
    return hour, minute


def parse_times(texts: list[str]) -> list[tuple[int, int]]:
    """Read times, validated, deduplicated, and sorted.

    Raises:
        ValueError: No time is given, or one isn't a 24-hour HH:MM time.
    """
    if not texts:
        raise ValueError("give at least one time, e.g. 07:00")
    return sorted({parse_time(t) for t in texts})


def fmt(t: tuple[int, int]) -> str:
    """Write a time as 24-hour HH:MM."""
    return f"{t[0]:02d}:{t[1]:02d}"


def next_run(times: list[tuple[int, int]], now: datetime) -> datetime | None:
    """Return the next wall-clock time after `now` that any of `times` comes round.

    Return None when there are no times.
    """
    candidates = []
    for h, m in times:
        t = now.replace(hour=h, minute=m, second=0, microsecond=0)
        candidates.append(t if t > now else t + timedelta(days=1))
    return min(candidates, default=None)


@dataclass
class Status:
    """What the scheduler says of a job.

    It says whether the job is written and loaded, its times, and its runs.
    """

    installed: bool
    loaded: bool
    times: list[tuple[int, int]] = field(default_factory=list)
    runs: str | None = None
    last_exit: str | None = None
    state: str | None = None
