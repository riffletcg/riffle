"""Define scheduled jobs and shared scheduling types, and tell the owner when a run fails."""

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
    label: str
    args: tuple[str, ...]  # riffle's arguments
    log: str  # its output, in the data folder
    interval: int | None = None  # seconds between runs; None: at set times of day


PREFIX = "gg.riffletcg.riffle"  # every job's label starts with it: riffletcg.gg, reversed
SYNC = Job(f"{PREFIX}-sync", ("sync",), "sync.log")
TRICKLE = Job(f"{PREFIX}-mtgo", ("mtgo", "trickle"), "mtgo-trickle.log", interval=600)
LABEL = SYNC.label
WATCH_EVERY = int(cadence.EVERY.total_seconds())  # a Mana Pool list lasts about 30 minutes: six tries
_TIME = re.compile(r"^(\d{1,2}):(\d{2})$")

Runner = Callable[[list[str]], subprocess.CompletedProcess]
# Seconds the notice command gets: a run's exit never waits longer on it.
NOTICE_WITHIN = 60


def watch_job(store: str) -> Job:
    """The job that runs `riffle watch <store>`."""
    return Job(f"{PREFIX}-watch-{store}", ("watch", store), f"watch-{store}.log", interval=WATCH_EVERY)


def _run(args: list[str], timeout: float | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(args, capture_output=True, text=True, timeout=timeout)


_tell: Runner = partial(_run, timeout=NOTICE_WITHIN)


def log_path(job: Job = SYNC) -> Path:
    return data_dir() / job.log


def failing_path(title: str) -> Path:
    """The mark a run that failed, and said so, leaves for the runs after it."""
    return data_dir() / "failing" / title.replace(" ", "-")


def ended(title: str, code: int, failed: Sequence[str], run: Runner = _tell) -> str | None:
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
        mark.write_text(times.now().isoformat(timespec="seconds") + "\n", encoding="utf-8")
    except (OSError, ValueError, subprocess.SubprocessError) as e:
        return str(e) or type(e).__name__
    return None


def parse_time(text: str) -> tuple[int, int]:
    """'07:00' or '7:00' -> (7, 0). 24-hour only; '7pm' and '25:00' are errors."""
    m = _TIME.match(text.strip())
    if not m:
        raise ValueError(f"'{text}' isn't a 24-hour HH:MM time (e.g. 07:00, 19:30)")
    hour, minute = int(m[1]), int(m[2])
    if hour > 23 or minute > 59:
        raise ValueError(f"'{text}' is out of range — hours 00–23, minutes 00–59")
    return hour, minute


def parse_times(texts: list[str]) -> list[tuple[int, int]]:
    """Validated, deduplicated, sorted."""
    if not texts:
        raise ValueError("give at least one time, e.g. 07:00")
    return sorted({parse_time(t) for t in texts})


def fmt(t: tuple[int, int]) -> str:
    return f"{t[0]:02d}:{t[1]:02d}"


def next_run(times: list[tuple[int, int]], now: datetime) -> datetime | None:
    """The next wall-clock time any of `times` comes round, after `now`."""
    candidates = []
    for h, m in times:
        t = now.replace(hour=h, minute=m, second=0, microsecond=0)
        candidates.append(t if t > now else t + timedelta(days=1))
    return min(candidates, default=None)


@dataclass
class Status:
    installed: bool
    loaded: bool
    times: list[tuple[int, int]] = field(default_factory=list)
    runs: str | None = None
    last_exit: str | None = None
    state: str | None = None
