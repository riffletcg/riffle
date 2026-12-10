"""Select the scheduler backend for this platform."""

import shutil
import sys
from pathlib import Path

from riffle.ops.schedule import jobs, launchd, systemd


def backend() -> str | None:
    """Return the scheduler this machine has.

    It's launchd on macOS, systemd on Linux where systemctl is on PATH, and none
    elsewhere.
    """
    if sys.platform == "darwin":
        return "launchd"
    if sys.platform == "linux" and shutil.which("systemctl"):
        return "systemd"
    return None


def supported() -> bool:
    """Say whether this machine has a scheduler to run the jobs."""
    return backend() is not None


def unsupported() -> str:
    """Return what the schedule commands say where there's no scheduler."""
    if sys.platform == "linux":
        return "scheduling needs systemd on Linux"
    return "scheduling runs on macOS (launchd) and Linux (systemd)"


def status(
    run: jobs.Runner = jobs._run, path: Path | None = None, job: jobs.Job = jobs.SYNC
) -> jobs.Status:
    """Return what this machine's scheduler says of the job."""
    if backend() == "systemd":
        return systemd.status(run=run, job=job)
    return launchd.status(run=run, job=job, path=path)


def install(
    times: list[tuple[int, int]],
    exe: Path | None = None,
    run: jobs.Runner = jobs._run,
    path: Path | None = None,
    job: jobs.Job = jobs.SYNC,
) -> Path:
    """Write the plist and (re)load it, or on Linux the job's systemd units.

    It replaces any existing job. An interval job takes no times.

    Returns:
        The plist's path, or on Linux the timer's.
    """
    if backend() == "systemd":
        return systemd.install(times, exe=exe, run=run, job=job)
    return launchd.install(times, exe=exe, run=run, job=job, path=path)


def remove(
    run: jobs.Runner = jobs._run, path: Path | None = None, job: jobs.Job = jobs.SYNC
) -> bool:
    """Unload and delete the plist, or on Linux the job's systemd units.

    Returns:
        True if there was anything to remove.
    """
    if backend() == "systemd":
        return systemd.remove(run=run, job=job)
    return launchd.remove(run=run, job=job, path=path)
