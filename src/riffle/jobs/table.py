"""The table of timer jobs: one row a job, read from ``jobs.toml``.

A row names the job, the command it runs, when it runs, and how long it may take. A job
runs on one or more of three timers: every so many seconds, at set times of day in UTC,
or after other jobs end well. Everything else a row may say has a default.

    name
        the job's name: lower-case words joined by hyphens
    command
        the command's words; a first word ``riffle`` is this installation's own
    timeout_seconds
        how long a run may take before it is stopped
    every_seconds
        run this often
    at
        run at these times in UTC, each "02:00" or "Sun 04:00"
    after
        run once any of these jobs has ended well; a name may hold ``*``
    retries
        how often a failed run is started again before the failure is told
    retry_seconds
        how long to wait before each of those
    account
        the system account the job runs as, where the scheduler has accounts
    credentials
        the names of the secrets the job is handed, and no other job's
    runbook
        what to read when the job fails

The table says nothing of what a command does.
"""

import re
from collections.abc import Mapping
from dataclasses import dataclass
from datetime import timedelta
from fnmatch import fnmatchcase
from pathlib import Path
from typing import Any

from riffle.common import files
from riffle.common.errors import Unreadable

VERSION = 1
SHIPPED = Path(__file__).with_name("jobs.toml")
NAME = re.compile(r"[a-z0-9]+(-[a-z0-9]+)*")
DAYS = ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
AT = re.compile(rf"(?:({'|'.join(DAYS)}) )?([01]\d|2[0-3]):([0-5]\d)")
KEYS = {
    "name",
    "command",
    "timeout_seconds",
    "every_seconds",
    "at",
    "after",
    "retries",
    "retry_seconds",
    "account",
    "credentials",
    "runbook",
}


@dataclass(frozen=True)
class At:
    """A time of day in UTC, on one day of the week or on every day."""

    hour: int
    minute: int
    day: str = ""

    def __str__(self) -> str:
        """Write the time as a row of the table gives it, such as ``Sun 04:30``."""
        return f"{self.day} {self.hour:02d}:{self.minute:02d}".strip()


@dataclass(frozen=True)
class Job:
    """One row of the table."""

    name: str
    command: tuple[str, ...]
    timeout: timedelta
    every: timedelta | None = None
    at: tuple[At, ...] = ()
    after: tuple[str, ...] = ()
    retries: int = 0
    retry: timedelta = timedelta(minutes=1)
    account: str = ""
    credentials: tuple[str, ...] = ()
    runbook: str = ""

    @property
    def period(self) -> timedelta | None:
        """Return the longest its own timers leave between two runs.

        It is None when the job only follows others.
        """
        spans = [self.every] if self.every else []
        if self.at:
            spans.append(timedelta(days=1 if any(not at.day for at in self.at) else 7))
        return min(spans, default=None)

    def follows(self, other: str) -> bool:
        """Say whether this job runs after the job of that name."""
        return other != self.name and any(
            fnmatchcase(other, pattern) for pattern in self.after
        )


@dataclass(frozen=True)
class Table:
    """Every job, by name, in the order the file lists them."""

    path: Path
    jobs: Mapping[str, Job]

    def job(self, name: str) -> Job:
        """Return the job of that name.

        Raises:
            KeyError: The table has no such job.
        """
        return self.jobs[name]

    def followers(self, name: str) -> list[Job]:
        """Return the jobs that run after the job of that name ends well."""
        return [job for job in self.jobs.values() if job.follows(name)]


def _job(row: Mapping[str, Any]) -> Job:
    unknown = sorted(set(row) - KEYS)
    if unknown:
        raise ValueError(
            f"the job {row.get('name', '?')!r} has keys the table does not know: "
            f"{unknown}"
        )
    name = row["name"]
    if not NAME.fullmatch(name):
        raise ValueError(
            f"{name!r} is not a job's name: lower-case words joined by hyphens"
        )
    command = tuple(row["command"])
    if not command or not all(isinstance(word, str) and word for word in command):
        raise ValueError(f"the command of {name} is not a list of words")
    times = []
    for text in row.get("at", ()):
        found = AT.fullmatch(text)
        if not found:
            raise ValueError(
                f"{name} runs at {text!r}, which is not a time such as 02:00 or Sun "
                "04:00"
            )
        times.append(At(int(found[2]), int(found[3]), found[1] or ""))
    job = Job(
        name=name,
        command=command,
        timeout=timedelta(seconds=int(row["timeout_seconds"])),
        every=timedelta(seconds=int(row["every_seconds"]))
        if "every_seconds" in row
        else None,
        at=tuple(times),
        after=tuple(row.get("after", ())),
        retries=int(row.get("retries", 0)),
        retry=timedelta(seconds=int(row.get("retry_seconds", 60))),
        account=row.get("account", ""),
        credentials=tuple(row.get("credentials", ())),
        runbook=row.get("runbook", ""),
    )
    if job.timeout <= timedelta(0) or (
        job.every is not None and job.every <= timedelta(0)
    ):
        raise ValueError(
            f"{name} has a time limit or an interval that is not above zero"
        )
    if not (job.every or job.at or job.after):
        raise ValueError(f"{name} has no timer: give every_seconds, at, or after")
    return job


def read(path: Path | None = None) -> Table:
    """Read the jobs table; the one shipped with this installation if no path is given.

    Raises:
        Unreadable: The file is not there, is not TOML, or holds a row that is not a
            job.
    """
    path = path or SHIPPED
    held = files.read_toml(path)
    if held is None:
        raise Unreadable(path, "is missing")
    try:
        if held.get("version") != VERSION:
            raise ValueError(
                f"it is version {held.get('version')!r}, and this Riffle reads "
                f"{VERSION}"
            )
        jobs: dict[str, Job] = {}
        for row in held.get("jobs", ()):
            job = _job(row)
            if job.name in jobs:
                raise ValueError(f"{job.name} is listed twice")
            jobs[job.name] = job
        for job in jobs.values():
            for pattern in job.after:
                if not any(
                    fnmatchcase(name, pattern) for name in jobs if name != job.name
                ):
                    raise ValueError(
                        f"{job.name} runs after {pattern!r}, which names no other job"
                    )
    except (KeyError, TypeError, ValueError) as e:
        why = f"has a job with no {e.args[0]}" if isinstance(e, KeyError) else str(e)
        raise Unreadable(path, why) from e
    return Table(path, jobs)
