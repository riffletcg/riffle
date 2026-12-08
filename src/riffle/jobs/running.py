"""The one run path: every timer job runs through here, and so does one run by hand.

A run takes the job's lock, runs the job's command with its time limit, appends one line
to the job log, lets the lock go, and exits with the command's exit code. A run that
finds the lock held does nothing but record ``locked``: another run is doing the work. A
command that passes its time limit is stopped, with everything it started, and recorded
as ``timeout``. A run that is itself told to stop records ``killed`` on its way out.

A run that ends well asks for each job that follows it, by leaving a request in that
job's own folder; the scheduler starts a job whose folder holds a request, and the job
takes the requests in as it starts. Requests left while a job is running are therefore
followed by exactly one more run of it, however many they are.

The command's output is passed through as it comes, for the scheduler's own journal.
"""

import os
import shutil
import signal
import subprocess
import sys
import threading
from collections.abc import Callable, Iterator, Sequence
from contextlib import contextmanager, suppress
from datetime import datetime
from pathlib import Path
from typing import IO

from riffle.common import files, locks, telemetry, times
from riffle.common.errors import Locked
from riffle.common.files import Layout
from riffle.jobs import log
from riffle.jobs import monitor as monitoring
from riffle.jobs import table as tables
from riffle.jobs.log import Run
from riffle.jobs.monitor import Monitor
from riffle.jobs.settings import Settings
from riffle.jobs.table import Table

PROGRAM = "riffle"
TIMED_OUT = 124
"""The exit code of a run whose command ran past its limit, as ``timeout`` gives it."""
STOPPED = 143
MISSING = 127
PATIENCE = 10.0
"""Seconds a command gets to end after it is asked to, before it is made to."""

Execute = Callable[[Sequence[str], float, IO[str]], tuple[int | None, str]]


class _Stop(BaseException):
    """The run was told to stop."""


def program() -> str:
    """Return this installation's executable in full, as a scheduler must get it."""
    running = Path(sys.argv[0])
    if running.name == PROGRAM and running.exists():
        return str(running.resolve())
    return shutil.which(PROGRAM) or PROGRAM


def words(command: Sequence[str]) -> list[str]:
    """Return a job's command as it is run.

    A first word ``riffle`` is this installation's own.
    """
    return [program() if command[0] == PROGRAM else command[0], *command[1:]]


def _end(process: subprocess.Popen[str]) -> None:
    """Stop a command and all it started: asked first, and made to when it does not."""
    for sign in (signal.SIGTERM, signal.SIGKILL):
        with suppress(ProcessLookupError):
            os.killpg(process.pid, sign)
        with suppress(subprocess.TimeoutExpired):
            process.wait(PATIENCE)
            return


def execute(
    command: Sequence[str], timeout: float, out: IO[str]
) -> tuple[int | None, str]:
    """Run a command, passing its output through, for at most so many seconds.

    Returns:
        The exit code, or None when the time limit stopped it, and the last line it
        printed.
    """
    try:
        process = subprocess.Popen(
            command,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            start_new_session=True,
        )
    except OSError as e:
        return MISSING, f"{command[0]} could not be started ({e})"
    last = [""]

    def copy() -> None:
        assert process.stdout is not None  # noqa: S101
        for line in process.stdout:
            out.write(line)
            out.flush()
            if line.strip():
                last[0] = line.strip()

    copying = threading.Thread(target=copy, daemon=True)
    copying.start()
    try:
        code: int | None = process.wait(timeout)
    except subprocess.TimeoutExpired:
        _end(process)
        code = None
    except BaseException:
        _end(process)
        raise
    copying.join(PATIENCE)
    return code, last[0]


@contextmanager
def _stoppable() -> Iterator[None]:
    """Turn a stop request into an exception, so a stopped run still writes its line."""

    def stop(number: int, frame: object) -> None:
        raise _Stop

    if threading.current_thread() is not threading.main_thread():
        yield
        return
    before = signal.signal(signal.SIGTERM, stop)
    try:
        yield
    finally:
        signal.signal(signal.SIGTERM, before)


def requests(layout: Layout, job: str) -> Path:
    """Return the folder where runs that are asked of a job wait."""
    return layout.jobs / "requests" / job


def _taken(layout: Layout, job: str) -> None:
    """Take in every request waiting for a job: the starting run answers them all."""
    folder = requests(layout, job)
    if folder.is_dir():
        for request in folder.iterdir():
            request.unlink(missing_ok=True)


def _ask(layout: Layout, job: str, by: str, at: datetime) -> None:
    files.atomic_write(requests(layout, job) / by, times.stamp(at) + "\n")


def run(
    name: str,
    *,
    table: Table | None = None,
    root: Path | None = None,
    settings: Settings | None = None,
    clock: Callable[[], datetime] = times.now,
    execute: Execute = execute,
    send: monitoring.Send = monitoring.post,
    out: IO[str] | None = None,
) -> int:
    """Run one job of the table once, and return the exit code to end with.

    Args:
        name: The job.
        table: The table of jobs; the one shipped when not given.
        root: The data directory; the one in use when not given.
        settings: This machine's settings; with none, nothing is pinged.
        clock: The clock.
        execute: Runs the command.
        send: Posts a ping.
        out: Where the command's output is passed on to; standard output when not given.

    Raises:
        KeyError: The table has no job of that name.
    """
    table = table or tables.read()
    job = table.job(name)
    layout = files.layout(root)
    checks = Monitor(settings or Settings(), send)
    started = clock()
    try:
        with (
            locks.lock(layout.jobs / "locks" / name),
            telemetry.span("jobs", "run", job=name) as span,
        ):
            before = log.going(layout, name)
            if before is not None:
                # The run that left this mark was killed before it could write its line.
                log.record(Run(name, before, None, log.KILLED), root=layout.root)
            log.started(layout, name, started)
            _taken(layout, name)
            checks.ping(name, monitoring.START)
            try:
                with _stoppable():
                    code, last = execute(
                        words(job.command),
                        job.timeout.total_seconds(),
                        out or sys.stdout,
                    )
            except _Stop:
                code, last, outcome = STOPPED, "", log.KILLED
            else:
                outcome = (
                    log.TIMEOUT if code is None else log.OK if code == 0 else log.FAILED
                )
                code = TIMED_OUT if code is None else code
            finished = clock()
            ended = Run(name, started, finished, outcome, code, last)
            log.record(ended, root=layout.root)
            log.mark(layout, name).unlink(missing_ok=True)
            span.set_attribute("outcome", outcome)
            span.set_attribute("code", code)
            if ended.failed:
                checks.ping(
                    name, monitoring.FAIL, monitoring.notice(ended, job.runbook)
                )
            else:
                monitoring.failing(layout, name).unlink(missing_ok=True)
                for follower in table.followers(name):
                    _ask(layout, follower.name, name, finished)
                checks.ping(name, text=last)
            return code
    except Locked:
        log.record(Run(name, started, clock(), log.LOCKED), root=layout.root)
        return 0
