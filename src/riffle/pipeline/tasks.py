"""The work the orchestrator schedules, as plain functions a person can run by hand.

Each task is one call into the platform: parse the new captures, build the public
datasets, build the owner's private dataset, verify the newest build, copy the public
datasets to the Mac, fetch pictures, and make the recognition index. ``run`` runs a task
by name and writes one line in the job log however it ends, so the job log says what ran
under the orchestrator as it does for the timer jobs. Nothing here imports the
orchestrator.

A task that finds nothing to do raises ``Skipped``, which is recorded as ``skipped`` and
is not a failure.
"""

from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Any

import riffle.build as build
import riffle.curation as curation
import riffle.pictures as picture_cache
from riffle.build import PRIVATE, NoInput
from riffle.build import recognition as indexing
from riffle.common import files, times
from riffle.common.errors import RiffleError
from riffle.jobs import Run, record
from riffle.jobs.log import FAILED, OK, SKIPPED
from riffle.jobs.tools import Runner, must
from riffle.jobs.tools import run as run_tool
from riffle.sources import definition
from riffle.sources.pictures import Served, served


class Skipped(RiffleError):
    """A task found nothing to do."""


class Failed(RiffleError):
    """A task ran and found its work wrong."""


@dataclass(frozen=True)
class Task:
    """One task: what it does, its function, and the command that runs it by hand."""

    name: str
    does: str
    function: Callable[..., str]
    command: tuple[str, ...] = ()
    """The command line's own command for the same work.

    It is empty where the task is the only way."""


def parse(*, root: Path | None = None) -> str:
    """Parse every capture a build would read that has no parsed form yet."""
    try:
        parsed = build.parse(root=root)
    except NoInput as e:
        raise Skipped(str(e)) from e
    return f"{len(parsed)} captures parsed"


def _built(made: build.Build) -> str:
    held = f", {', '.join(made.held)} held" if made.held else ""
    return f"build {made.id}: {len(made.tables)} tables{held}"


def build_public(*, root: Path | None = None) -> str:
    """Build every public dataset from the store's captures."""
    return _built(build.build(root=root))


def build_private(*, root: Path | None = None) -> str:
    """Build the owner's private dataset from his own captures and the public build."""
    return _built(build.build([PRIVATE], root=root))


def verify(*, root: Path | None = None) -> str:
    """Make the newest kept build again and compare the two.

    Raises:
        Skipped: No build is kept.
        Failed: The two differ where they must not.
    """
    kept = build.builds(root=root)
    if not kept:
        raise Skipped("no build is kept, so there is nothing to verify")
    found = build.verify(kept[-1], root=root)
    if not found.ok:
        differ = ", ".join(found.content or found.bytes)
        raise Failed(f"build {found.build} made again differs in {differ}")
    return f"build {found.build} made again is the build kept"


def sync(target: str, *, root: Path | None = None, runner: Runner = run_tool) -> str:
    """Copy the folder of each public dataset that is current to the Mac, with rsync.

    Each dataset's folder lands at the same place under the target as under ``builds``,
    so the Mac holds the very files reef serves. The private dataset is never copied:
    the Mac builds its own. Which build the Mac reads each dataset from is the Mac's to
    say.

    Args:
        target: Where rsync copies to: the Mac's ``builds`` folder, as ``host:path``.
        root: The data directory; the one in use when not given.
        runner: What runs rsync.

    Raises:
        Skipped: No target is named, or no public dataset is current.
        Failed: rsync ended with an error.
    """
    if not target:
        raise Skipped("no Mac is named to copy the build to")
    served = {
        dataset: named
        for dataset, named in build.served(root=root).items()
        if dataset != PRIVATE
    }
    if not served:
        raise Skipped("no public dataset is current, so there is nothing to copy")
    folders = [f"{named}/{dataset}/" for dataset, named in sorted(served.items())]
    command = ["rsync", "--archive", "--delete", "--relative", *folders, target]
    try:
        must(runner, command, cwd=files.layout(root).builds)
    except RiffleError as e:
        raise Failed(str(e)) from e
    return f"copied {', '.join(sorted(served))} to {target}"


def _catalog(root: Path | None) -> str:
    """Return the build the catalog is read from now.

    Raises:
        Skipped: No catalog has been built.
    """
    found = build.current(indexing.CATALOG, root=root)
    if found is None:
        raise Skipped("no catalog is current, so there are no printings to read")
    return found


def _picture_sources() -> list[Served]:
    """Return what each source that serves pictures says of them."""
    defined = (served(definition.read(table)) for table in curation.sources().values())
    return [each for each in defined if each is not None]


def pictures(*, root: Path | None = None) -> str:
    """Fetch a picture of every artwork in the current catalog to the private cache.

    Raises:
        Skipped: No catalog is current, or no source serves pictures.
    """
    printings = build.rows(_catalog(root), indexing.CATALOG, "printings", root=root)
    sources = _picture_sources()
    if not sources:
        raise Skipped("no source's definition says it serves pictures")
    done = picture_cache.fetch(picture_cache.wanted(printings), sources, root=root)
    said = (
        f"{len(done.kept)} pictures kept, {done.already} already held, "
        f"{len(done.missing)} missing, {len(done.failed)} failed"
    )
    stopped = "".join(
        f"; {source} {why}" for source, why in sorted(done.stopped.items())
    )
    return said + stopped


def recognition(*, root: Path | None = None) -> str:
    """Make the recognition index of each game that has the numbers for one.

    The indexes are made from the current catalog.

    Each index is kept with its printings in the build it was made from, in the folder
    ``recognition.folder`` names.

    Raises:
        Skipped: No catalog is current, or no game has the numbers for an index.
    """
    build_id = _catalog(root)
    games = sorted(indexing.recognised())
    if not games:
        raise Skipped(
            "no game declares recognition with the numbers a scan is decided by"
        )
    made = []
    for game in games:
        index = indexing.index(build_id, game, root=root)
        index.write(indexing.folder(build_id, game, root=root))
        made.append(
            f"{game} {index.entries} entries, {len(index.unpictured)} printings "
            "unpictured"
        )
    return f"build {build_id}: {'; '.join(made)}"


TASKS = {
    task.name: task
    for task in (
        Task("parse", "parse new captures", parse, ("riffle", "build", "parse")),
        Task(
            "build",
            "build the public datasets",
            build_public,
            ("riffle", "build", "run"),
        ),
        Task(
            "build-private",
            "build the private dataset",
            build_private,
            ("riffle", "build", "run", PRIVATE),
        ),
        Task(
            "verify-build",
            "verify the newest build",
            verify,
            ("riffle", "build", "verify"),
        ),
        Task("sync", "copy the public datasets to the Mac", sync),
        Task("pictures", "fetch pictures", pictures),
        Task("recognition-index", "make the recognition index", recognition),
    )
}


def run(
    name: str, *args: Any, clock: Callable[[], datetime] = times.now, **kwargs: Any
) -> str:
    """Run one task by name and write its line in the job log, however it ends.

    Args:
        name: The task.
        args: What the task takes before its keywords.
        clock: The clock the line is stamped by.
        kwargs: What the task takes by keyword; ``root`` also says whose job log it is.

    Returns:
        What the task said it did.

    Raises:
        Exception: Whatever the task raised, except ``Skipped``, once it is recorded.
    """
    root = kwargs.get("root")
    started = clock()
    try:
        said = TASKS[name].function(*args, **kwargs)
    except Skipped as e:
        record(Run(name, started, clock(), SKIPPED, 0, str(e)), root=root)
        return str(e)
    except Exception as e:
        record(Run(name, started, clock(), FAILED, 1, str(e)), root=root)
        raise
    record(Run(name, started, clock(), OK, 0, said), root=root)
    return said
