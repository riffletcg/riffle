"""Run a build: choose captures, parse and transform them, judge tables, and keep them.

A build is a folder under ``builds/`` named by when it started and the code that ran it.
It holds each table as one Parquet file under its dataset, the manifest that says what
went in and what came out, and dbt's own manifest and results. A build is written beside
its final place and renamed there whole, so a build that failed leaves nothing a reader
could take for one.

``builds/current`` says which build each dataset is read from. It is one link, moved
once a build in one rename, to a folder that has a link a dataset. A dataset whose
quality gates held stays on the build it was read from before, and the other datasets
move on. A build in which every dataset is held does not move ``current`` at all.

``verify`` makes a kept build again from the captures its manifest lists and compares
the two, file by file and row by row. The rows are the same wherever a build is made
again; the files are too where the engine and the machine are the ones that made it.
"""

import os
import shutil
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass
from datetime import datetime
from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Any

import pyarrow as pa
import pyarrow.parquet as pq

import riffle.curation as curation
from riffle.build import (
    export,
    inputs,
    loading,
    manifests,
    parsing,
    project,
    quality,
    registry,
)
from riffle.build.export import Table
from riffle.build.inputs import NoInput
from riffle.build.parsing import Parsed
from riffle.build.project import PRIVATE, Failed, Project
from riffle.build.quality import Judged
from riffle.captures import Capture, places
from riffle.common import files, locks, times, version
from riffle.common.errors import RiffleError, Unreadable

CURRENT = "current"
SERVED = ".served"
DATABASE = "riffle.duckdb"
"""The build's database; it is named for no schema inside it."""
MATCHING = "matching"
"""The model, and the manifest's key, that say how other sources' ids were matched."""
OWNED = "tag:private"
"""The models of the private dataset, and the staging models of the owner's files."""
SPAN = "days"
"""The column of a table counted over spans of days; 0 is the span of every event."""


class Unknown(RiffleError):
    """A dataset was named that the project does not release."""


@dataclass(frozen=True)
class Build:
    """A kept build: its id, folder, tables, and what the quality gates came to."""

    id: str
    path: Path
    inputs: tuple[Capture, ...]
    tables: tuple[Table, ...]
    quality: dict[str, Judged]
    current: dict[str, str | None]
    """The build each dataset is read from now.

    It is this one, or the one before for a held dataset."""
    notices: tuple[str, ...]

    @property
    def held(self) -> tuple[str, ...]:
        """Return the datasets a quality gate held."""
        return tuple(
            dataset for dataset, judged in sorted(self.quality.items()) if judged.held
        )


@dataclass(frozen=True)
class Verified:
    """What making a build again and comparing the two came to."""

    build: str
    engine: dict[str, str]
    """The versions of what decides a file's bytes, where the build was made again."""
    bytes: tuple[str, ...]
    """The tables whose files differ."""
    content: tuple[str, ...]
    """The tables whose rows differ, or that only one of the two has."""
    notes: tuple[str, ...]
    """How the place the build was made again differs from the place it was made."""

    @property
    def ok(self) -> bool:
        """Say whether the build made again is the build kept.

        The rows must be the same wherever it is made again; the files must be too where
        nothing that decides their bytes differs.
        """
        return not self.content and (bool(self.notes) or not self.bytes)


@dataclass(frozen=True)
class _Made:
    parsed: tuple[Parsed, ...]
    tables: tuple[Table, ...]
    judged: dict[str, Judged]
    matching: tuple[dict[str, Any], ...]


@cache
def declared() -> Project:
    """Return what the project declares, read once a process."""
    with TemporaryDirectory(prefix="riffle-project-") as scratch:
        return project.read(Path(scratch))


def _built() -> tuple[str, ...]:
    """Return every dataset the project builds, the private one too."""
    return tuple(sorted({model.dataset for model in declared().tables()}))


def _datasets(asked: Sequence[str] | None) -> tuple[str, ...]:
    """Return the datasets to build: those asked for, or all but the private dataset.

    Raises:
        Unknown: One asked for is not built, or the private dataset is asked for with
            others.
    """
    built = _built()
    unknown = sorted(set(asked or ()) - set(built))
    if unknown:
        raise Unknown(
            f"no dataset is named {', '.join(unknown)}; the datasets are "
            f"{', '.join(built)}"
        )
    if PRIVATE in (asked or ()) and set(asked or ()) != {PRIVATE}:
        raise Unknown(
            f"the {PRIVATE} dataset is built alone, from the owner's files and the "
            "build served now"
        )
    return (
        tuple(dataset for dataset in built if dataset in asked)
        if asked
        else _public(built)
    )


def _public(datasets: Iterable[str]) -> tuple[str, ...]:
    return tuple(dataset for dataset in datasets if dataset != PRIVATE)


def _kept(scratch: Path, work: Path, name: str, under: str) -> None:
    """Keep one of dbt's own files beside the tables."""
    found = scratch / "target" / name
    if found.exists():
        (work / "dbt").mkdir(exist_ok=True)
        shutil.copy(found, work / "dbt" / under)


def _make(
    work: Path,
    captures: Iterable[Capture],
    datasets: Sequence[str],
    created: datetime,
    before: dict[str, dict[str, Any]],
    root: Path | None,
    curated: Path | None,
) -> _Made:
    """Build the tables of some datasets from captures into a folder.

    Raises:
        ShapeChanged: A capture fits no version of its feed's shape.
        Failed: A model did not build, or a test could not run.
    """
    parsed = tuple(parsing.parse(captures, declared().feeds, root=root))
    owned = PRIVATE in datasets
    selection = registry.read(curated).selected(declared().models)
    chosen = project.Chosen(
        (f"+{OWNED}",) if owned else (),
        (*selection.left_out, *(() if owned else (OWNED,))),
    )
    gates = curation.quality(curated).gates
    variables = {
        "providers": {
            table: list(games) for table, games in sorted(selection.providers.items())
        },
        "gates": {
            name: {"threshold": gate.threshold or 0}
            for name, gate in sorted(gates.items())
        },
    }
    scratch = work / "scratch"
    database = scratch / DATABASE
    scratch.mkdir(parents=True)
    rows = {
        (dataset, table["table"]): table["rows"]
        for dataset, held in before.items()
        for table in held["tables"]
        if table["dataset"] == dataset
    }
    matching = [each for held in before.values() for each in held.get(MATCHING, ())]
    with loading.prepared(database) as held:
        loading.inputs(held, declared().feeds, parsed)
        loading.curated(held, curated)
        loading.run(held, created, rows, matching, _all_time(before, root))
        if owned:
            loading.served(
                held,
                {
                    dataset: _folder(CURRENT, dataset, root)
                    for dataset in _public(served(root=root))
                },
            )
    project.run(scratch, database, variables, chosen)
    _kept(scratch, work, "manifest.json", "manifest.json")
    _kept(scratch, work, "run_results.json", "run_results.json")
    results = project.tested(scratch, database, variables, chosen)
    _kept(scratch, work, "run_results.json", "test_results.json")
    checks = project.read(scratch, variables).checks
    kept = [
        model
        for model in declared().tables(selection.left_out)
        if model.dataset in datasets
    ]
    with loading.connect(database) as held:
        tables = tuple(export.write(held, model, work) for model in kept)
        found, names = [], []
        if not owned:
            found = held.execute(f"select * from {MATCHING} order by source").fetchall()
            names = [column[0] for column in held.description or ()]
    shutil.rmtree(scratch)
    return _Made(
        parsed,
        tables,
        quality.judge(datasets, checks, results, gates),
        tuple(dict(zip(names, row, strict=True)) for row in found),
    )


def _all_time(
    before: dict[str, dict[str, Any]], root: Path | None
) -> dict[tuple[str, str], int]:
    """Return the rows over every event of each table counted over spans.

    They come from the builds read from now.
    """
    found = {}
    for dataset, held in before.items():
        for table in held["tables"]:
            if table["dataset"] == dataset:
                path = where(held["build_id"], dataset, table["table"], root=root)
                if SPAN in pq.read_schema(path).names:
                    days = pq.read_table(path, columns=[SPAN]).column(SPAN).to_pylist()
                    found[(dataset, table["table"])] = days.count(0)
    return found


def _inputs(
    datasets: Sequence[str],
    until: datetime | None,
    root: Path | None,
    curated: Path | None,
) -> tuple[Capture, ...]:
    """Return the captures a build reads: the owner's files only for the private one.

    The private dataset is built over the tables a build serves now, so a machine that
    holds only the owner's files and a copy of the served build can build it.

    Raises:
        NoInput: The store holds none of them, or no build serves the tables the private
            dataset is built over.
    """
    chosen = inputs.chosen(declared().feeds, until=until, root=root, curated=curated)
    if PRIVATE not in datasets:
        chosen = tuple(capture for capture in chosen if capture.store != places.OWNER)
    elif not _public(served(root=root)):
        raise NoInput(
            f"no build is served, and the {PRIVATE} dataset is built over the one that "
            "is"
        )
    if not chosen:
        raise NoInput("the store holds no capture these datasets are built from")
    return chosen


def _before(datasets: Sequence[str], root: Path | None) -> dict[str, dict[str, Any]]:
    """Return the manifest of the build each dataset is read from now.

    A dataset never built has none.
    """
    found = {}
    for dataset in datasets:
        build = current(dataset, root=root)
        if build is not None:
            found[dataset] = manifest(build, root=root)
    return found


def _serve(builds: Path, build: str, links: dict[str, str]) -> None:
    """Point ``current`` at a folder with a link a dataset, in one rename."""
    served = builds / SERVED / build
    served.mkdir(parents=True)
    for dataset, target in sorted(links.items()):
        (served / dataset).symlink_to(Path("..") / ".." / target / dataset)
    fresh = builds / f".{CURRENT}.new"
    fresh.unlink(missing_ok=True)
    fresh.symlink_to(Path(SERVED) / build)
    fresh.replace(builds / CURRENT)


def parse(
    captures: Iterable[Capture] | None = None,
    *,
    root: Path | None = None,
    curated: Path | None = None,
) -> list[Parsed]:
    """Parse captures into the rows the staging models read.

    With none given, parse those a build would read.

    Raises:
        NoInput: No captures were given and the store holds none a staging model reads.
        ShapeChanged: A capture fits no version of its feed's shape.
    """
    feeds = declared().feeds
    read = (
        inputs.chosen(feeds, root=root, curated=curated)
        if captures is None
        else captures
    )
    return parsing.parse(read, feeds, root=root)


def build(
    datasets: Sequence[str] | None = None,
    *,
    root: Path | None = None,
    curated: Path | None = None,
    until: datetime | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Build:
    """Build tables from the store's captures and read each passing dataset from them.

    Args:
        datasets: The datasets to build; every one the project releases when not given.
        root: The data directory; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.
        until: Leave out captures their source made at or after this time.
        clock: The clock the build is named by.

    Raises:
        Unknown: A dataset asked for is not released.
        NoInput: The store holds no capture a staging model reads.
        ShapeChanged: A capture fits no version of its feed's shape.
        Failed: A model did not build, a test could not run, or the build's name is
            taken.
        Locked: Another build is running.
    """
    asked = _datasets(datasets)
    builds = files.layout(root).builds
    with locks.lock(builds / "lock"):
        created = clock()
        named = f"{times.compact(created)}-{manifests.commit() or version()}"
        final = builds / named
        work = builds / f".{named}.partial"
        if final.exists():
            raise Failed(f"{final} is already a build; a build is never written twice")
        shutil.rmtree(work, ignore_errors=True)
        try:
            captures = _inputs(asked, until, root, curated)
            before = _before(asked, root)
            made = _make(work, captures, asked, created, before, root, curated)
            links = {dataset: current(dataset, root=root) for dataset in _built()}
            links |= {
                dataset: named
                for dataset, judged in made.judged.items()
                if not judged.held
            }
            notices = tuple(parsing.notices(made.parsed))
            files.write_json(
                work / manifests.NAME,
                manifests.written(
                    named,
                    created,
                    os.environ.get(manifests.IMAGE),
                    manifests.curated(curated),
                    made.parsed,
                    made.tables,
                    made.judged,
                    links,
                    made.matching,
                    notices,
                ),
            )
            work.rename(final)
        except BaseException:
            shutil.rmtree(work, ignore_errors=True)
            raise
        if any(not judged.held for judged in made.judged.values()):
            _serve(
                builds,
                named,
                {dataset: target for dataset, target in links.items() if target},
            )
        return Build(named, final, captures, made.tables, made.judged, links, notices)


def _differing(
    kept: Sequence[dict[str, Any]], made: Sequence[Table], digest: str
) -> tuple[str, ...]:
    """Name the tables one digest tells apart, and those only one of two builds has."""
    first = {f"{table['dataset']}.{table['table']}": table[digest] for table in kept}
    again = {f"{table.dataset}.{table.table}": getattr(table, digest) for table in made}
    return tuple(
        name
        for name in sorted(set(first) | set(again))
        if first.get(name) != again.get(name)
    )


def verify(
    build_id: str, *, root: Path | None = None, curated: Path | None = None
) -> Verified:
    """Remake a kept build from the captures its manifest lists, and compare the two.

    The tables are compared twice: by the digest of each file, and by the digest of its
    rows. Where the engine, the machine, the writer's settings, or curation is not what
    the build was made with, the result says so, and only the rows are expected to be
    the same.

    Args:
        build_id: The build to verify.
        root: The data directory; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.

    Raises:
        Unreadable: The build is not kept.
        NoInput: The store no longer holds one of the build's captures.
    """
    kept = manifest(build_id, root=root)
    now = {
        "engine": manifests.engine(),
        "environment": manifests.environment(os.environ.get(manifests.IMAGE)),
        "parquet": export.SETTINGS,
        "curation": manifests.curated(curated)["sha256"],
    }
    then = {name: kept[name] for name in now} | {"curation": kept["curation"]["sha256"]}
    notes = tuple(
        f"the {name} is not the one the build was made with"
        for name in now
        if now[name] != then[name]
    )
    datasets = sorted({table["dataset"] for table in kept["tables"]})
    with TemporaryDirectory(dir=files.layout(root).builds, prefix=".verify-") as work:
        made = _make(
            Path(work) / "again",
            inputs.named(kept["inputs"], root=root),
            datasets,
            times.parse(kept["created"]),
            {},
            root,
            curated,
        )
    return Verified(
        kept["build_id"],
        now["engine"],
        _differing(kept["tables"], made.tables, "sha256"),
        _differing(kept["tables"], made.tables, "content_sha256"),
        notes,
    )


def builds(*, root: Path | None = None) -> list[str]:
    """List the kept builds' ids, oldest first."""
    folder = files.layout(root).builds
    return sorted(path.parent.name for path in folder.glob(f"[!.]*/{manifests.NAME}"))


def served(*, root: Path | None = None) -> dict[str, str]:
    """Return the build each dataset is read from now; empty before the first build."""
    links = (files.layout(root).builds / CURRENT).glob("*")
    return {
        link.name: link.resolve().parent.name for link in sorted(links) if link.is_dir()
    }


def current(dataset: str, *, root: Path | None = None) -> str | None:
    """Return the build a dataset is read from now; None when it was never built."""
    return served(root=root).get(dataset)


def _folder(build_id: str, dataset: str, root: Path | None) -> Path:
    """Return a build's folder for a dataset, following ``current`` to its build."""
    folder = files.layout(root).builds / build_id / dataset
    if not folder.is_dir():
        which = (
            f"no build is current for {dataset}"
            if build_id == CURRENT
            else f"build {build_id} is not kept"
        )
        raise Unreadable(folder, f"{which}, or it has no {dataset} dataset")
    return folder.resolve()


def manifest(build_id: str, *, root: Path | None = None) -> dict[str, Any]:
    """Return a kept build's manifest.

    Raises:
        Unreadable: The build is not kept.
    """
    path = files.layout(root).builds / build_id / manifests.NAME
    if build_id.startswith(".") or not path.is_file():
        raise Unreadable(path, f"build {build_id} is not kept")
    return manifests.read(path)


def where(build_id: str, dataset: str, table: str, *, root: Path | None = None) -> Path:
    """Return the Parquet file of one table of a build.

    The build id ``current`` names the build a dataset is read from now.
    """
    path = _folder(build_id, dataset, root) / f"{table}.parquet"
    if not path.is_file():
        raise Unreadable(path, "the build has no such table")
    return path


def read(
    build_id: str, dataset: str, table: str, *, root: Path | None = None
) -> pa.Table:
    """Read one table of a build as an Arrow table."""
    return pq.read_table(where(build_id, dataset, table, root=root))


def rows(
    build_id: str, dataset: str, table: str, *, root: Path | None = None
) -> list[dict[str, Any]]:
    """Read one table of a build as its rows, each a dictionary by column."""
    found: list[dict[str, Any]] = read(build_id, dataset, table, root=root).to_pylist()
    return found
