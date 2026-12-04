"""The job log: one line for every run of every job, however it ended.

A line says which job ran, when the run started and finished, how it ended, the command's
exit code, and the last line the command printed. Lines are appended to one file a month,
by the month the run started in, under ``jobs/log`` in the data directory, and never
changed. A run that is going has a mark under ``jobs/running`` from its start to its line,
so a run that was killed outright, and so wrote no line, leaves its mark behind: the next
run of the job writes the line the killed one could not, and until then the mark says when
it started.

Any scheduler's job records its runs here through ``record``, so one log says what ran.
"""

import json
import os
from collections.abc import Iterator
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path

from riffle.common import files, times
from riffle.common.errors import Unreadable
from riffle.common.files import Layout

OK = "ok"
FAILED = "failed"
TIMEOUT = "timeout"
"""The run passed its time limit and was stopped."""
LOCKED = "locked"
"""Another run of the job was going, so this one did nothing."""
KILLED = "killed"
"""The run was stopped from outside before its command ended."""
SKIPPED = "skipped"
"""The run found nothing to do."""
QUIET = frozenset({OK, LOCKED, SKIPPED})
"""The outcomes that are not a failure."""


@dataclass(frozen=True)
class Run:
    """One run of one job."""

    job: str
    started: datetime
    finished: datetime | None
    """None when the run was killed and nothing saw it end."""
    outcome: str
    code: int | None = None
    last: str = ""
    """The last line the command printed."""

    @property
    def failed(self) -> bool:
        return self.outcome not in QUIET

    def line(self) -> str:
        """Write the run as its line of the log."""
        return json.dumps(
            {
                "job": self.job,
                "started": times.stamp(self.started),
                "finished": None if self.finished is None else times.stamp(self.finished),
                "outcome": self.outcome,
                "code": self.code,
                "last": self.last,
            },
            ensure_ascii=False,
        )


def parse(line: str, where: object = "the job log") -> Run:
    """Read one line of the log.

    Raises:
        Unreadable: The line is not a run.
    """
    try:
        entry = json.loads(line)
        finished = entry["finished"]
        return Run(
            job=entry["job"],
            started=times.parse(entry["started"]),
            finished=None if finished is None else times.parse(finished),
            outcome=entry["outcome"],
            code=entry["code"],
            last=entry.get("last", ""),
        )
    except (KeyError, TypeError, ValueError) as e:
        raise Unreadable(str(where), f"holds a line that is not a run ({e!r})") from e


def _folder(layout: Layout) -> Path:
    return layout.jobs / "log"


def record(run: Run, *, root: Path | None = None) -> None:
    """Append a run to the log."""
    at = run.started
    files.append_line(_folder(files.layout(root)) / f"{at:%Y}" / f"{at:%m}.jsonl", run.line())


def read(layout: Layout, newest_first: bool = False) -> Iterator[Run]:
    """Read the log a month at a time, each month's runs in the order written, or newest first."""
    months = sorted(_folder(layout).glob("[0-9][0-9][0-9][0-9]/[0-9][0-9].jsonl"))
    for path in reversed(months) if newest_first else months:
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError) as e:
            raise Unreadable(path, f"cannot be read ({e})") from e
        for line in reversed(lines) if newest_first else lines:
            yield parse(line, path)


def mark(layout: Layout, job: str) -> Path:
    """Return where a run of a job that is going keeps its mark."""
    return layout.jobs / "running" / f"{job}.json"


def started(layout: Layout, job: str, at: datetime) -> None:
    """Leave the mark of a run that has just started."""
    files.write_json(mark(layout, job), {"job": job, "started": times.stamp(at), "pid": os.getpid()})


def going(layout: Layout, job: str) -> datetime | None:
    """Return when the run that left a job's mark started; None when no mark is there."""
    held = files.read_json(mark(layout, job))
    try:
        return None if held is None else times.parse(held["started"])
    except (KeyError, TypeError, ValueError) as e:
        raise Unreadable(mark(layout, job), f"is not the mark of a run ({e!r})") from e
