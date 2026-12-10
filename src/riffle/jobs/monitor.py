"""Checking in with a monitor off the machine, and telling a person that a job failed.

A notice from this machine is sent only when a job runs and fails. A job that never
runs, a timer left stopped, or a machine that is off makes no noise, so each job that
must run has a check on a hosted monitor: the run pings it when it starts, when it ends
well, and when it fails, and the monitor raises the alarm when the pings stop. A check's
address takes the ping for a run that ended well; ``/start`` and ``/fail`` after it take
the other two, the convention healthchecks.io and the monitors compatible with it share.

A failure notice is one short message: the job, how its last run ended, the last line it
printed, and what to read. It is posted to the address the settings name and sent with
the failure ping. One is sent for each run of failures, not for each failed run: the
first failure leaves a mark, later ones send nothing, and a run that ends well removes
it.

Nothing here raises for a network failure: a ping that does not arrive must never fail
the job it reports on.
"""

import urllib.error
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlsplit

from riffle.common import files, times
from riffle.common.files import Layout
from riffle.jobs import log
from riffle.jobs.log import Run
from riffle.jobs.settings import Settings
from riffle.jobs.table import Table

START, FAIL = "start", "fail"
WITHIN = 10.0
"""Seconds a ping or a notice gets; a run's exit never waits longer on one."""

Send = Callable[[str, bytes], None]


def post(address: str, body: bytes) -> None:
    """Post a few bytes to an https address.

    Raises:
        OSError: The address is not https, or nothing took the post.
    """
    if urlsplit(address).scheme != "https":
        raise OSError(
            f"{urlsplit(address).scheme or 'no scheme'}: only an https address is "
            "posted to"
        )
    request = urllib.request.Request(address, data=body, method="POST")  # noqa: S310
    try:
        with urllib.request.urlopen(request, timeout=WITHIN) as answer:  # noqa: S310
            answer.read()
    except (urllib.error.URLError, ValueError) as e:
        raise OSError(str(e)) from e


@dataclass(frozen=True)
class Monitor:
    """The hosted monitor's checks and notice address in one machine's settings."""

    settings: Settings
    send: Send = post

    def ping(self, job: str, phase: str = "", text: str = "") -> str:
        """Ping a job's check; return why the ping did not arrive, or nothing.

        Args:
            job: The job.
            phase: ``start`` or ``fail``; empty for a run that ended well.
            text: A line the monitor keeps with the ping.
        """
        address = self.settings.check(job)
        if not address:
            return ""
        return self._post(address.rstrip("/") + (f"/{phase}" if phase else ""), text)

    def tell(self, text: str) -> str:
        """Post a notice for a person; return why it did not arrive, or nothing."""
        return (
            self._post(self.settings.notify_url, text)
            if self.settings.notify_url
            else ""
        )

    def _post(self, address: str, text: str) -> str:
        try:
            self.send(address, text.encode("utf-8"))
        except OSError as e:
            # The address is a secret, so the reason is given without it.
            return str(e).replace(address, "the address") or type(e).__name__
        return ""


def failing(layout: Layout, job: str) -> Path:
    """Return where a job that failed, and said so, leaves its mark for later runs."""
    return layout.jobs / "failing" / job


def last_run(layout: Layout, job: str) -> Run | None:
    """Return a job's newest run on record.

    A run killed outright comes before any line the log holds.
    """
    began = log.going(layout, job)
    if began is not None:
        return Run(job, began, None, log.KILLED)
    return next(
        (run for run in log.read(layout, newest_first=True) if run.job == job), None
    )


def notice(run: Run, runbook: str) -> str:
    """Write the message that says a run failed."""
    how = {
        log.TIMEOUT: "passed its time limit and was stopped",
        log.KILLED: "was stopped before it ended",
    }.get(run.outcome, f"failed with exit code {run.code}")
    said = [f"{run.job} {how}; it started {times.stamp(run.started)}."]
    if run.last:
        said.append(f"Its last line: {run.last}")
    if runbook:
        said.append(f"Runbook: {runbook}.")
    return " ".join(said)


def notify(
    job: str, table: Table, monitor: Monitor, *, root: Path | None = None
) -> str:
    """Tell a person that a job's last run failed, once for each run of failures.

    The mark is left only once the notice has arrived somewhere, so a notice that could
    not be sent is tried again by the next failed run.

    Returns:
        The notice; empty when the last run did not fail or its failure was told
        already.
    """
    layout = files.layout(root)
    run = last_run(layout, job)
    told = failing(layout, job)
    if run is None or not run.failed or told.exists():
        return ""
    text = notice(run, table.job(job).runbook)
    settings = monitor.settings
    arrived = [
        not sent(text)
        for address, sent in (
            (settings.check(job), lambda said: monitor.ping(job, FAIL, said)),
            (settings.notify_url, monitor.tell),
        )
        if address
    ]
    if any(arrived):
        files.atomic_write(told, times.stamp(times.now()) + "\n")
    return text
