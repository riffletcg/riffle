"""Copies of the store off the machine, and proof that a copy restores.

A backup is taken after every collector's run that kept something: the three stores, the
collectors' state, and the digests, to every copy the settings name, each a restic
repository. Once a night everything else goes too, except what can be made again from
the captures. Where the data directory is on a ZFS dataset, a backup reads a snapshot
taken for it, so every file in it is from one moment; elsewhere it reads the live
directory. The snapshot has one name and is taken anew each time, and restic is run
inside it, so a file's path in a backup is its path under the data directory wherever
that is mounted.

What makes a copy safe from this machine is outside this module: each repository is
reached through a front that only appends, and the far side keeps deleted and
overwritten objects for a time. Nothing here forgets a snapshot or prunes a repository,
and this machine holds no key that could.

After a copy is taken, the size of every index journal as the copy holds it is written
down. A line a journal has gained since is a capture that copy does not hold yet, which
is how ``unprotected`` counts them without asking the repository.

A restore names its snapshot; ``latest`` is refused, because the newest snapshot is the
one most likely to hold a mistake. What is restored is proved the way the store proves
itself: every record against its index line and its SHA-256, and the index against the
digests. A drill does this into a scratch folder from the newest snapshot before a day,
times it, and writes down how it went.
"""

import json
import shutil
import time
from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

import riffle.captures as captures
from riffle.captures import index, places
from riffle.common import files, times
from riffle.common.files import Layout
from riffle.jobs import tools
from riffle.jobs.settings import BadSettings, Copy, Settings
from riffle.jobs.tools import Failed, Runner

SET = ("captures", "captures-private", "captures-owner", "state", "digests")
"""What a backup after a collector's run holds."""
LEFT_OUT = ("builds", "parsed", "pictures", "releases", "drill", "second")
"""What the nightly backup leaves out: it is remade from the captures, or is scratch."""
COLLECT, NIGHTLY = "collect", "nightly"
HELD = "riffle-backup"
DAILY = "riffle-daily-"
KEEP = timedelta(days=30)
PARTS = 12
"""How many weekly readings read the whole of a repository back."""
VERSION = 1
NOTHING_NEW = "nothing was kept since the last backup"


@dataclass(frozen=True)
class Copied:
    """One snapshot taken in one copy."""

    copy: str
    snapshot: str
    at: datetime


@dataclass(frozen=True)
class Backed:
    """What one backup came to."""

    copies: tuple[Copied, ...] = ()
    skipped: str = ""
    """Why nothing was copied, when nothing needed to be."""


@dataclass(frozen=True)
class Snapshot:
    """One snapshot a copy holds."""

    id: str
    at: datetime
    tags: tuple[str, ...]


@dataclass(frozen=True)
class Restored:
    """A snapshot restored, and whether the store in it proves itself."""

    copy: str
    snapshot: str
    target: Path
    captures: int
    digests: int
    wrong: tuple[str, ...] = ()
    """What a record, an index line, or a digest does not match, a line each."""

    @property
    def ok(self) -> bool:
        """Say whether everything matched."""
        return not self.wrong


@dataclass(frozen=True)
class Drill:
    """One restore drill."""

    at: datetime
    restored: Restored
    taken: datetime
    """When the snapshot it restored was taken."""
    seconds: float


def _restic(copy: Copy, *words: str) -> list[str]:
    files_ = [
        "--repository-file",
        str(copy.repository_file),
        "--password-file",
        str(copy.password_file),
    ]
    return ["restic", *files_, *words]


def _env(settings: Settings) -> Mapping[str, str] | None:
    """Return what restic's own rclone needs to find its remotes.

    Return None when the settings don't say where.
    """
    return (
        {"RCLONE_CONFIG": str(settings.rclone_config)}
        if settings.rclone_config
        else None
    )


def _copies(settings: Settings) -> tuple[Copy, ...]:
    if not settings.copies:
        raise BadSettings(
            "the settings name no copy to back up to: add [jobs.backup.copies.<name>]"
        )
    return settings.copies


@contextmanager
def frozen(settings: Settings, layout: Layout, runner: Runner) -> Iterator[Path]:
    """Hand over the data directory as it is at one moment.

    Where there is a dataset, it is a snapshot's.
    """
    if not settings.dataset:
        yield layout.root
        return
    held = f"{settings.dataset}@{HELD}"
    # A run that was killed leaves its snapshot; that there is none to destroy is no
    # error.
    runner(["zfs", "destroy", held], None, None)
    tools.must(runner, ["zfs", "snapshot", held])
    try:
        asked = ["zfs", "get", "-H", "-o", "value", "mountpoint", settings.dataset]
        mount = Path(tools.must(runner, asked).strip())
        try:
            under = layout.root.resolve().relative_to(mount)
        except ValueError:
            where = f"the dataset {settings.dataset}, mounted at {mount}"
            raise BadSettings(f"{layout.root} is not on {where}") from None
        yield mount / ".zfs" / "snapshot" / HELD / under
    finally:
        runner(["zfs", "destroy", held], None, None)


def journals(root: Path) -> dict[str, int]:
    """Return each index journal's size under a data directory, by its path under it."""
    return {
        path.relative_to(root).as_posix(): path.stat().st_size
        for name in places.STORES
        for path in sorted((root / name).glob("index/*/*/*.journal"))
    }


def _record(layout: Layout, copy: str) -> Path:
    return layout.jobs / "backup" / f"{copy}.json"


def last(layout: Layout, copy: str) -> dict[str, Any]:
    """Return what was recorded when a copy was last taken; empty when it never was."""
    held = files.read_json(_record(layout, copy), {})
    return held if isinstance(held, dict) else {}


def _snapshot(out: str) -> str:
    """Read the id of the snapshot a backup made from what restic printed."""
    for line in reversed(out.splitlines()):
        try:
            said = json.loads(line)
        except ValueError:
            said = None
        if (
            isinstance(said, dict)
            and said.get("message_type") == "summary"
            and said.get("snapshot_id")
        ):
            return str(said["snapshot_id"])
    raise Failed("restic backup ended well and named no snapshot")


def backup(
    settings: Settings,
    *,
    root: Path | None = None,
    everything: bool = False,
    now: datetime | None = None,
    runner: Runner = tools.run,
) -> Backed:
    """Take a backup to every copy the settings name.

    Args:
        settings: This machine's settings.
        root: The data directory; the one in use when not given.
        everything: Take the nightly backup: all of the data directory that cannot be
            made again, and the folders the settings add.
        now: The time; the clock's when not given.
        runner: Runs restic and zfs.

    Raises:
        BadSettings: The settings name no copy, or a dataset the data directory is not
            on.
        Failed: A copy could not be taken. Every copy is tried before this is raised.
    """
    copies = _copies(settings)
    layout = files.layout(root)
    now = now or times.now()
    with frozen(settings, layout, runner) as view:
        sizes = journals(view)
        if not everything and all(
            last(layout, copy.name).get("journals") == sizes for copy in copies
        ):
            return Backed(skipped=NOTHING_NEW)
        if everything:
            paths = sorted(
                path.name for path in view.iterdir() if path.name not in LEFT_OUT
            )
            paths += [str(path) for path in settings.also]
        else:
            paths = [name for name in SET if (view / name).exists()]
        tag = NIGHTLY if everything else COLLECT
        # restic reads --time as local time; its snapshots then carry the job's clock.
        taking = (
            "backup",
            "--json",
            "--time",
            now.astimezone().strftime("%Y-%m-%d %H:%M:%S"),
            "--tag",
            tag,
        )
        done, failed = [], []
        for copy in copies:
            ran = runner(_restic(copy, *taking, *paths), view, _env(settings))
            try:
                if ran.code != 0:
                    said = (ran.err.strip() or ran.out.strip()).splitlines()
                    raise Failed(
                        f"exit code {ran.code}: "
                        f"{said[-1] if said else 'restic said nothing'}"
                    )
                taken = Copied(copy.name, _snapshot(ran.out), now)
            except Failed as e:
                failed.append(f"the backup to {copy.name} failed ({e})")
            else:
                held = {
                    "version": VERSION,
                    "at": times.stamp(now),
                    "snapshot": taken.snapshot,
                    "tag": tag,
                    "journals": sizes,
                }
                files.write_json(_record(layout, copy.name), held)
                done.append(taken)
    if failed:
        raise Failed("; ".join(failed))
    return Backed(tuple(done))


def unprotected(layout: Layout, copy: str) -> tuple[int, datetime | None]:
    """Count the captures a copy lacks, and say when the oldest of them was captured."""
    covered = last(layout, copy).get("journals", {})
    count, oldest = 0, None
    for name in journals(layout.root):
        path = layout.root / name
        with path.open("rb") as f:
            f.seek(int(covered.get(name, 0)))
            lines = f.read().decode("utf-8").splitlines()
        for line in lines:
            at = index.parse(line, name.split("/")[0], path).at
            count += 1
            oldest = at if oldest is None else min(oldest, at)
    return count, oldest


def read_back(
    settings: Settings,
    *,
    root: Path | None = None,
    now: datetime | None = None,
    runner: Runner = tools.run,
) -> int:
    """Have each copy check itself and read back a twelfth of its data, by the week.

    Returns:
        Which part was read, counted from one; twelve weekly readings read it all.

    Raises:
        Failed: A copy did not check out.
    """
    now = now or times.now()
    # Weeks counted without a break, so the turn of a year repeats no part.
    part = now.date().toordinal() // 7 % PARTS + 1
    for copy in _copies(settings):
        tools.must(
            runner,
            _restic(copy, "check", f"--read-data-subset={part}/{PARTS}"),
            None,
            _env(settings),
        )
    held = {"version": VERSION, "at": times.stamp(now), "part": part, "of": PARTS}
    files.write_json(files.layout(root).jobs / "backup" / "read.json", held)
    return part


def daily(
    settings: Settings, *, now: datetime | None = None, runner: Runner = tools.run
) -> tuple[str, list[str]]:
    """Snapshot the dataset for the day, and destroy daily snapshots older than a month.

    Returns:
        The day's snapshot, and the ones destroyed.

    Raises:
        BadSettings: The settings name no dataset.
        Failed: zfs refused.
    """
    if not settings.dataset:
        raise BadSettings(
            "the settings name no ZFS dataset to snapshot: set dataset under "
            "[jobs.backup]"
        )
    now = now or times.now()
    mine = f"{settings.dataset}@{DAILY}"
    asked = [
        "zfs",
        "list",
        "-H",
        "-o",
        "name",
        "-t",
        "snapshot",
        "-d",
        "1",
        settings.dataset,
    ]
    listed = tools.must(runner, asked)
    held = [name for name in listed.split() if name.startswith(mine)]
    today = f"{mine}{now:%Y%m%d}"
    if today not in held:
        tools.must(runner, ["zfs", "snapshot", today])
    first = f"{mine}{now - KEEP:%Y%m%d}"
    old = [name for name in held if name < first and name.removeprefix(mine).isdigit()]
    for name in old:
        tools.must(runner, ["zfs", "destroy", name])
    return today, old


def snapshots(
    settings: Settings, copy: str, *, runner: Runner = tools.run
) -> list[Snapshot]:
    """List the snapshots a copy holds, oldest first.

    Raises:
        Failed: The copy could not be listed.
    """
    out = tools.must(
        runner,
        _restic(settings.copy(copy), "snapshots", "--json"),
        None,
        _env(settings),
    )
    try:
        found = [
            Snapshot(
                str(one["id"]), times.parse(one["time"]), tuple(one.get("tags") or ())
            )
            for one in json.loads(out)
        ]
    except (KeyError, TypeError, ValueError) as e:
        raise Failed(
            f"restic listed the snapshots of {copy} in a form that cannot be read "
            f"({e!r})"
        ) from e
    return sorted(found, key=lambda snapshot: snapshot.at)


def restore(
    settings: Settings,
    copy: str,
    snapshot: str,
    target: Path,
    *,
    runner: Runner = tools.run,
) -> Restored:
    """Restore a named snapshot of a copy into an empty folder, and prove its store.

    Args:
        settings: This machine's settings.
        copy: The copy to restore from.
        snapshot: The snapshot's id.
        target: The folder to restore into, which becomes a data directory.
        runner: Runs restic.

    Raises:
        BadSettings: The snapshot is ``latest``, or the settings name no such copy.
        Failed: The target holds something, or restic could not restore.
    """
    if snapshot == "latest":
        raise BadSettings(
            "a restore names its snapshot: list them, and choose one from before the "
            "mistake"
        )
    if target.exists() and any(target.iterdir()):
        raise Failed(
            f"{target} holds something already, and a restore writes only into an "
            "empty folder"
        )
    words = _restic(
        settings.copy(copy), "restore", snapshot, "--target", str(target), "--verify"
    )
    tools.must(runner, words, None, _env(settings))
    report = captures.fsck(root=target)
    kept, wrong = captures.digests.check(root=target)
    found = [str(finding) for finding in report.open]
    return Restored(
        copy, snapshot, target, report.captures, len(kept), (*found, *wrong)
    )


def _drills(layout: Layout) -> Path:
    return layout.jobs / "drills.jsonl"


def drill(
    settings: Settings,
    copy: str,
    *,
    before: datetime | None = None,
    root: Path | None = None,
    scratch: Path | None = None,
    now: datetime | None = None,
    runner: Runner = tools.run,
) -> Drill:
    """Restore into scratch a copy's newest snapshot before a time; prove and record it.

    Args:
        settings: This machine's settings.
        copy: The copy to restore from.
        before: Take the newest snapshot from before this time; from before now when not
            given.
        root: The data directory; the one in use when not given.
        scratch: The folder to restore into; ``drill`` in the data directory when not
            given. It is emptied before and removed after.
        now: The time; the clock's when not given.
        runner: Runs restic.

    Raises:
        Failed: The copy holds no snapshot from before that time, or could not be
            restored.
    """
    layout = files.layout(root)
    now = now or times.now()
    held = [
        one
        for one in snapshots(settings, copy, runner=runner)
        if one.at <= (before or now)
    ]
    if not held:
        raise Failed(
            f"{copy} holds no snapshot from before {times.stamp(before or now)}"
        )
    scratch = scratch or layout.root / "drill"
    shutil.rmtree(scratch, ignore_errors=True)
    started = time.monotonic()
    try:
        restored = restore(settings, copy, held[-1].id, scratch, runner=runner)
    finally:
        seconds = round(time.monotonic() - started, 1)
        shutil.rmtree(scratch, ignore_errors=True)
    done = Drill(now, restored, held[-1].at, seconds)
    files.append_line(
        _drills(layout),
        json.dumps(
            {
                "at": times.stamp(now),
                "copy": copy,
                "snapshot": restored.snapshot,
                "taken": times.stamp(done.taken),
                "seconds": seconds,
                "captures": restored.captures,
                "digests": restored.digests,
                "wrong": list(restored.wrong),
            }
        ),
    )
    return done


@dataclass(frozen=True)
class Standing:
    """How one copy stands, for the status."""

    copy: str
    at: datetime | None
    """When it was last taken."""
    snapshot: str
    waiting: int
    """Captures it does not hold yet."""
    oldest: datetime | None
    """When the oldest of those was captured."""
    drilled: dict[str, Any] = field(default_factory=dict)
    """Its last restore drill, as written down."""


def standing(settings: Settings, layout: Layout) -> list[Standing]:
    """Say how each copy stands: its last backup, what it lacks, and its last drill."""
    drills: dict[str, dict[str, Any]] = {}
    if _drills(layout).exists():
        for line in _drills(layout).read_text(encoding="utf-8").splitlines():
            one = json.loads(line)
            drills[one["copy"]] = one
    found = []
    for copy in settings.copies:
        held = last(layout, copy.name)
        waiting, oldest = unprotected(layout, copy.name)
        at = times.parse(held["at"]) if "at" in held else None
        drilled = drills.get(copy.name, {})
        found.append(
            Standing(copy.name, at, held.get("snapshot", ""), waiting, oldest, drilled)
        )
    return found
