"""The scheduler's units from the job table: systemd's on Linux, launchd's on macOS.

Every unit runs its job through ``riffle jobs run <name>``, so the scheduler only
decides when; the lock, the time limit, the log line, and the pings are the run path's.

For systemd a job is a service, a timer when it runs on the clock, and a path unit when
it runs after other jobs: the path unit starts the service whenever the job's folder of
requests holds one, and looks again when a run ends, so requests left during a run are
followed by one more. A service is given a time limit a little past the job's own, so
the run path's limit acts first and writes the log line. A failed run is started again
as often as the row allows, and only when those are used up does the unit fail and the
notice go out. Where the units are the system's, a job with an account runs as it, in
the group ``riffle``, and is handed the secrets its row names and no others.

launchd has one file a job, in the user's own domain. It knows no accounts, no secrets,
and no retries, so a row's are left out there; a failed run tells of itself. Its
calendar is the machine's local time, so a time of day is converted when the units are
written and is an hour out after the clocks change, until they are written again.

``install`` writes what the table asks for and removes units of jobs no longer in it;
with ``check`` it changes nothing and says what differs.
"""

import os
import plistlib
import sys
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle.common import files, times
from riffle.jobs import running, tools
from riffle.jobs.table import DAYS, At, Job, Table
from riffle.jobs.tools import Runner

SYSTEMD, LAUNCHD = "systemd", "launchd"
UNIT = "riffle-job-"
LABEL = "gg.riffletcg.job."
NOTIFY = f"{UNIT}notify@.service"
GROUP = "riffle"
GRACE = timedelta(seconds=30)
"""How long past a job's limit its unit waits, so the run path's limit acts first."""
SECRETS = Path("/etc/riffle/credentials")

MISSING, DIFFERENT, EXTRA = "missing", "different", "extra"
WRITTEN, REMOVED = "written", "removed"


@dataclass(frozen=True)
class Target:
    """Where and how one machine's units are written."""

    kind: str
    folder: Path
    program: str
    data: Path
    system: bool = False
    """Whether the units are the system's, with accounts and secrets, or one user's."""
    secrets: Path = SECRETS
    zone: Callable[[datetime], datetime] = datetime.astimezone
    """Turns a UTC time into the machine's local time."""


@dataclass(frozen=True)
class Change:
    """One unit that is not as the table asks, or that an install wrote or removed."""

    unit: str
    what: str

    def __str__(self) -> str:
        """Write the change as the unit and what is wrong with it or was done to it."""
        return f"{self.unit}: {self.what}"


def target(
    root: Path | None = None, folder: Path | None = None, kind: str | None = None
) -> Target:
    """Describe this machine: its scheduler, where its units go, and its program.

    The program is this installation's.
    """
    kind = kind or (LAUNCHD if sys.platform == "darwin" else SYSTEMD)
    system = kind == SYSTEMD and os.geteuid() == 0
    if folder is None:
        if kind == LAUNCHD:
            folder = Path.home() / "Library" / "LaunchAgents"
        elif system:
            folder = Path("/etc/systemd/system")
        else:
            home = os.environ.get("XDG_CONFIG_HOME")
            folder = (
                (Path(home) if home else Path.home() / ".config") / "systemd" / "user"
            )
    return Target(
        kind, folder, running.program(), files.layout(root).root.resolve(), system
    )


def _word(word: str) -> str:
    """Write one word of a systemd command line.

    A systemd command line reads ``%`` and ``$`` and splits at spaces.
    """
    word = word.replace("\\", "\\\\").replace("%", "%%").replace("$", "$$")
    return (
        '"' + word.replace('"', '\\"') + '"'
        if any(c.isspace() or c in "\"'" for c in word)
        else word
    )


def _seconds(span: timedelta) -> str:
    return f"{int(span.total_seconds())}s"


def _calendar(at: At) -> str:
    return f"{at.day + ' ' if at.day else ''}*-*-* {at.hour:02d}:{at.minute:02d}:00 UTC"


def _secret(entry: str, secrets: Path) -> str:
    name, _eq, held = entry.partition("=")
    return f"{name}:{secrets / (held or name)}"


def _told(to: Target) -> list[str]:
    """Return what a unit tells its job: where the data is.

    A system unit also says where the settings are.
    """
    told = [f"RIFFLE_DATA={to.data}"]
    if to.system:
        # A system account has no home to keep settings in, so they are the file beside
        # the secrets.
        told.append(f"XDG_CONFIG_HOME={to.secrets.parent.parent}")
    return [f"Environment={_word(one)}" for one in told]


def _service(job: Job, to: Target) -> str:
    unit = [
        f"Description=Riffle's job {job.name}",
        f"OnFailure={NOTIFY.replace('@', '@' + job.name)}",
    ]
    service = [
        "Type=oneshot",
        f"ExecStart={_word(to.program)} jobs run {job.name}",
        *_told(to),
        f"TimeoutStartSec={_seconds(job.timeout + GRACE)}",
    ]
    if job.retries:
        # Every start within the span counts against the burst, so the span covers them
        # all.
        span = (job.timeout + GRACE + job.retry) * (job.retries + 1)
        unit += [
            f"StartLimitIntervalSec={_seconds(span)}",
            f"StartLimitBurst={job.retries + 1}",
        ]
        service += ["Restart=on-failure", f"RestartSec={_seconds(job.retry)}"]
    if to.system:
        if job.account:
            service += [f"User={job.account}", f"Group={GROUP}", "UMask=0002"]
        service += [
            f"LoadCredential={_secret(entry, to.secrets)}" for entry in job.credentials
        ]
    return "\n".join(["[Unit]", *unit, "", "[Service]", *service, ""])


def _notify(to: Target) -> str:
    service = [
        "Type=oneshot",
        f"ExecStart={_word(to.program)} jobs notify %i",
        *_told(to),
    ]
    if to.system:
        service += [
            f"Group={GROUP}",
            "UMask=0002",
            f"LoadCredential={_secret('notify', to.secrets)}",
        ]
    said = "Description=Riffle tells that its job %i failed"
    return "\n".join(["[Unit]", said, "", "[Service]", *service, ""])


def _timer(job: Job) -> str:
    rules = []
    if job.every:
        rules += [f"OnBootSec={_seconds(min(job.every, timedelta(minutes=1)))}"]
        rules += [f"OnUnitActiveSec={_seconds(job.every)}"]
    if job.at:
        rules += [f"OnCalendar={_calendar(at)}" for at in job.at] + ["Persistent=true"]
    head = ["[Unit]", f"Description=When Riffle's job {job.name} runs", "", "[Timer]"]
    return "\n".join(
        [*head, *rules, "AccuracySec=1s", "", "[Install]", "WantedBy=timers.target", ""]
    )


def _path(job: Job, to: Target) -> str:
    asked = running.requests(files.layout(to.data), job.name)
    rules = [f"DirectoryNotEmpty={str(asked).replace('%', '%%')}", "MakeDirectory=true"]
    if to.system:
        rules.append("DirectoryMode=2775")
    head = ["[Unit]", f"Description=Riffle's job {job.name} is asked for", "", "[Path]"]
    return "\n".join([*head, *rules, "", "[Install]", "WantedBy=paths.target", ""])


def _local(at: At, to: Target, on: datetime) -> dict[str, int]:
    """Return a UTC time, daily or on a weekday, as launchd's calendar in local time."""
    day = DAYS.index(at.day) if at.day else on.weekday()
    coming = on + timedelta(days=(day - on.weekday()) % 7)
    there = to.zone(
        coming.replace(hour=at.hour, minute=at.minute, second=0, microsecond=0)
    )
    when = {"Hour": there.hour, "Minute": there.minute}
    if at.day:
        # launchd counts Sunday as 0.
        when["Weekday"] = (there.weekday() + 1) % 7
    return when


def _plist(job: Job, to: Target, on: datetime) -> str:
    layout = files.layout(to.data)
    out = str(layout.jobs / "output" / f"{job.name}.log")
    held: dict[str, object] = {
        "Label": LABEL + job.name,
        "ProgramArguments": [to.program, "jobs", "run", job.name, "--notify"],
        "EnvironmentVariables": {"RIFFLE_DATA": str(to.data)},
        "StandardOutPath": out,
        "StandardErrorPath": out,
    }
    if job.every:
        held["StartInterval"] = int(job.every.total_seconds())
    if job.at:
        held["StartCalendarInterval"] = [_local(at, to, on) for at in job.at]
    if job.after:
        held["QueueDirectories"] = [str(running.requests(layout, job.name))]
    return plistlib.dumps(held, sort_keys=True).decode("utf-8")


def render(table: Table, to: Target, on: datetime | None = None) -> dict[str, str]:
    """Return every unit the table asks for on a machine, by the unit's file name.

    Args:
        table: The table of jobs.
        to: The machine.
        on: The day whose local time launchd's calendar is written for; today when not
            given.
    """
    on = (on or times.now()).astimezone(UTC)
    units: dict[str, str] = {}
    for job in table.jobs.values():
        if to.kind == LAUNCHD:
            units[f"{LABEL}{job.name}.plist"] = _plist(job, to, on)
        else:
            units[f"{UNIT}{job.name}.service"] = _service(job, to)
            if job.every or job.at:
                units[f"{UNIT}{job.name}.timer"] = _timer(job)
            if job.after:
                units[f"{UNIT}{job.name}.path"] = _path(job, to)
    if to.kind == SYSTEMD:
        units[NOTIFY] = _notify(to)
    return units


def _ours(to: Target) -> list[str]:
    pattern = f"{LABEL}*.plist" if to.kind == LAUNCHD else f"{UNIT}*"
    return sorted(path.name for path in to.folder.glob(pattern))


def drift(table: Table, to: Target) -> list[Change]:
    """Say how a machine's units differ from the table's, changing nothing."""
    wanted = render(table, to)
    found = []
    for name, text in wanted.items():
        path = to.folder / name
        if not path.exists():
            found.append(Change(name, MISSING))
        elif path.read_text(encoding="utf-8") != text:
            found.append(Change(name, DIFFERENT))
    return found + [Change(name, EXTRA) for name in _ours(to) if name not in wanted]


def _manager(to: Target) -> list[str]:
    return ["systemctl"] if to.system else ["systemctl", "--user"]


def _domain() -> str:
    return f"gui/{os.getuid()}"


def _starts(name: str) -> bool:
    """Say whether a unit file is one the scheduler starts: a timer or a path unit."""
    return name.endswith((".timer", ".path"))


def install(
    table: Table, to: Target, *, check: bool = False, runner: Runner = tools.run
) -> list[Change]:
    """Write a table's units on a machine, start them, and remove dropped jobs' units.

    Args:
        table: The table of jobs.
        to: The machine.
        check: Change nothing, and say how the units differ from the table.
        runner: Runs the scheduler's own commands.

    Returns:
        With ``check``, what differs. Otherwise what was written and what was removed.

    Raises:
        Failed: The scheduler refused a unit.
    """
    found = drift(table, to)
    if check:
        return found
    wanted = render(table, to)
    done = []
    for change in found:
        path = to.folder / change.unit
        if change.what == EXTRA:
            if to.kind == LAUNCHD:
                runner(["launchctl", "bootout", f"{_domain()}/{path.stem}"], None, None)
            elif _starts(change.unit):
                runner([*_manager(to), "disable", "--now", change.unit], None, None)
            path.unlink()
            done.append(Change(change.unit, REMOVED))
        else:
            files.atomic_write(path, wanted[change.unit])
            done.append(Change(change.unit, WRITTEN))
    if to.kind == LAUNCHD:
        for change in done:
            if change.what == WRITTEN:
                label = Path(change.unit).stem
                # A job that is not loaded cannot be unloaded, which is no error.
                runner(["launchctl", "bootout", f"{_domain()}/{label}"], None, None)
                tools.must(
                    runner,
                    ["launchctl", "bootstrap", _domain(), str(to.folder / change.unit)],
                )
    else:
        tools.must(runner, [*_manager(to), "daemon-reload"])
        started = [name for name in wanted if _starts(name)]
        if started:
            tools.must(runner, [*_manager(to), "enable", "--now", *started])
    return done
