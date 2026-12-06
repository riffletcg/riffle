"""What the jobs' tests share: a clock a test moves, a small table, and tools that answer as told."""

from collections.abc import Callable, Mapping, Sequence
from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle.jobs import table as tables
from riffle.jobs.table import Table
from riffle.jobs.tools import Done

NOW = datetime(2026, 12, 2, 12, 0, tzinfo=UTC)
MINUTE = timedelta(minutes=1)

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
    """Tools that record every call and answer by the first rule that matches its words."""

    def __init__(self, *rules: tuple[Sequence[str], Callable[..., Done] | Done]) -> None:
        self.rules = list(rules)
        self.calls: list[list[str]] = []
        self.envs: list[Mapping[str, str] | None] = []

    def __call__(self, command: Sequence[str], cwd: Path | None = None, env=None) -> Done:
        self.calls.append(list(command))
        self.envs.append(env)
        for words, answer in self.rules:
            if all(word in command for word in words):
                return answer(command, cwd) if callable(answer) else answer
        return Done(0)

    def ran(self, *words: str) -> list[list[str]]:
        """Return the calls that hold every one of these words."""
        return [call for call in self.calls if all(word in call for word in words)]
