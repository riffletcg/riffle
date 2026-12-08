"""Helpers the jobs' tests share.

A clock a test moves, a small table, tools that answer as told, a feed's captures, and
the job log read back.
"""

from collections.abc import Callable, Mapping, Sequence
from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle.common import files
from riffle.jobs import log
from riffle.jobs import table as tables
from riffle.jobs.table import Table
from riffle.jobs.tools import Done
from tests.unit.captures.support import TARGETS, keep

NOW = datetime(2026, 12, 2, 12, 0, tzinfo=UTC)
MINUTE = timedelta(minutes=1)
DAY = timedelta(days=1)

TABLE = """
version = 1

[[jobs]]
name = "collect-one"
command = ["riffle", "captures", "collect", "one"]
every_seconds = 300
timeout_seconds = 600
account = "riffle-collect"
credentials = ["monitor=monitor-collect-one"]
runbook = "a feed is late or failing"

[[jobs]]
name = "backup"
command = ["riffle", "jobs", "backup"]
after = ["collect-*"]
timeout_seconds = 3600
retries = 2
retry_seconds = 300
account = "riffle-backup"
credentials = ["monitor=monitor-backup", "restic-password-first"]
runbook = "a backup failed"

[[jobs]]
name = "nightly"
command = ["true"]
at = ["02:00", "Sun 04:30"]
timeout_seconds = 60
"""


class Clock:
    """A clock that moves a minute every time it is read, so a run takes time."""

    def __init__(self, now: datetime = NOW, step: timedelta = MINUTE) -> None:
        self.now = now
        self.step = step

    def __call__(self) -> datetime:
        at = self.now
        self.now += self.step
        return at


def table(tmp_path: Path, text: str = TABLE) -> Table:
    """Write a table of jobs and read it back."""
    path = tmp_path / "jobs.toml"
    path.write_text(text, encoding="utf-8")
    return tables.read(path)


class Tools:
    """Tools that record each call and answer by the first rule matching its words."""

    def __init__(
        self, *rules: tuple[Sequence[str], Callable[..., Done] | Done]
    ) -> None:
        self.rules = list(rules)
        self.calls: list[list[str]] = []
        self.envs: list[Mapping[str, str] | None] = []

    def __call__(
        self, command: Sequence[str], cwd: Path | None = None, env=None
    ) -> Done:
        self.calls.append(list(command))
        self.envs.append(env)
        for words, answer in self.rules:
            if all(word in command for word in words):
                return answer(command, cwd) if callable(answer) else answer
        return Done(0)

    def ran(self, *words: str) -> list[list[str]]:
        """Return the calls that hold every one of these words."""
        return [call for call in self.calls if all(word in call for word in words)]


def daily(root: Path, days: int = 16, until: datetime = NOW - MINUTE) -> None:
    """Keep a feed that publishes once a day, the last at the time given."""
    for back in reversed(range(days)):
        keep(
            root,
            TARGETS["cardkingdom"],
            until - back * DAY,
            f'{{"meta": {{}}, "data": [{back}]}}'.encode(),
        )


def logged(root: Path) -> list[tuple[str, str, str]]:
    """Return each run in the job log as its job, its outcome, and its last line."""
    return [(run.job, run.outcome, run.last) for run in log.read(files.layout(root))]
