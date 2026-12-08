"""Free space where Riffle keeps its data, and how fast it's going.

Riffle keeps everything it fetches and deletes nothing, so its data folder only grows:
about 1.4 GB a day once every Scryfall file is kept. Each online sync records the disk's
free space in <data_dir>/disk.jsonl, and warns when it's under WARN_BELOW or when the
days left at the rate free space fell over the last week are under WARN_DAYS: the disk
fills from anything on the machine, not only Riffle, and a watch cut off mid-write loses
a price day for good.
"""

import json
import shutil
from collections.abc import Callable
from contextlib import suppress
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

from riffle import times
from riffle.config import data_dir
from riffle.progress import Tracker

# Free space, in bytes, under which a sync warns.
WARN_BELOW = 50 * 10**9
# Days of free space left at this week's rate under which a sync warns.
WARN_DAYS = 14
WEEK = timedelta(days=7)
DAY = timedelta(days=1)


def log_path() -> Path:
    """Return the file each sync's free-space reading is recorded in."""
    return data_dir() / "disk.jsonl"


def history() -> list[tuple[datetime, int]]:
    """Return recorded free-space readings, oldest first, skipping unreadable lines."""
    try:
        text = log_path().read_text(encoding="utf-8")
    except OSError:
        return []
    out = []
    for raw in text.splitlines():
        with suppress(ValueError, KeyError, TypeError):
            line = json.loads(raw)
            out.append((datetime.fromisoformat(line["at"]), int(line["free"])))
    return out


def rate(history: list[tuple[datetime, int]], at: datetime, free: int) -> float | None:
    """Return the bytes a day free space fell since a reading of the last week.

    The reading is the oldest of the last week that is at least a day old. The rate is
    under 0 when free space rose; None without such a reading.
    """
    past = [(t, f) for t, f in history if at - WEEK <= t <= at - DAY]
    if not past:
        return None
    then, was = past[0]
    return (was - free) / ((at - then) / DAY)


def days_left(
    history: list[tuple[datetime, int]], at: datetime, free: int
) -> float | None:
    """Return the days until the disk is full at the rate free space fell this week.

    Return None unless it fell.
    """
    fell = rate(history, at, free)
    return free / fell if fell and fell > 0 else None


def check(tracker: Tracker, usage: Callable[[Path], Any] = shutil.disk_usage) -> None:
    """Record free disk space, and warn on its own step when it's low or filling fast.

    A disk that can't be read or written fails the step, never the sync.
    """
    at = times.now()
    readings = history()
    try:
        folder = data_dir()
        folder.mkdir(parents=True, exist_ok=True)
        free = int(usage(folder).free)
        with log_path().open("a", encoding="utf-8") as f:
            f.write(json.dumps({"at": at.isoformat(), "free": free}) + "\n")
    except OSError as e:
        tracker.step("disk").fail(f"free space unknown ({e})")
        return
    left = days_left(readings, at, free)
    if free >= WARN_BELOW and (left is None or left >= WARN_DAYS):
        return
    note = f"{free / 1e9:,.0f} GB free" + (
        f", under {WARN_BELOW / 1e9:,.0f} GB" if free < WARN_BELOW else ""
    )
    if left is not None:
        note += f"; about {left:,.0f} days left at {free / left / 1e9:,.1f} GB a day"
    tracker.step("disk").warn(note)
