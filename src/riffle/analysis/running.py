"""Every analysis, by name, and the one way each is run.

An analysis is a function from what it is given to a report. ``perform`` gives it the
build to read, the lists to read, its parameters, and a seed where it draws at random;
writes its report into a folder of its own, outside the repository; and writes the run
record beside it and into the store. An analysis only reads: no build, capture, or list
file is changed by one.

Which lists an analysis reads is said once for all of them: the owner's (``owned``, the
default), the public lists of the metagame dataset (``published``), or the list files in
a folder or one file, narrowed to the names given. An analysis is never written for a
fixed set of lists.
"""

import importlib
import secrets
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from typing import Any

import riffle.build as build
import riffle.lists as lists
from riffle.analysis import report as reporting
from riffle.analysis import run_record
from riffle.analysis.report import Report
from riffle.build import manifests
from riffle.common import files, hashing, times, version
from riffle.common.errors import RiffleError

OWNED, PUBLISHED = lists.OWNED, lists.PUBLISHED
LICENSE = "https://creativecommons.org/licenses/by/4.0/"
ANALYSES = {
    "mana-base": "riffle.analysis.mana_base",
    "mulligan": "riffle.analysis.mulligan",
    "legality": "riffle.analysis.legality_summary",
    "pricing": "riffle.analysis.pricing_summary",
    "ownership": "riffle.analysis.ownership_summary",
    "similarity": "riffle.analysis.similarity_summary",
    "metagame": "riffle.analysis.metagame_summary",
    "colours": "riffle.analysis.colours",
    "gap-replay": "riffle.analysis.gap_replay",
    "merge": "riffle.analysis.merge",
    "distance": "riffle.analysis.distance",
    "core-and-flex": "riffle.analysis.core_flex",
    "shape": "riffle.analysis.shape",
}
"""Each analysis's name, and the module whose ``ANALYSIS`` it is."""
LISTS = ("search", "catalog", "private", "metagame")
"""What an analysis of lists reads: the lists and the release they resolve against."""


class Refused(RiffleError):
    """An analysis that does not exist, or was given what it cannot take."""


@dataclass(frozen=True)
class Parameter:
    """A value an analysis takes, its kind, its default, and what it means."""

    name: str
    kind: type
    default: Any
    help: str


@dataclass(frozen=True)
class Context:
    """What an analysis gets: where to read, which lists, parameters, and its seed."""

    build_id: str = build.CURRENT
    root: Path | None = None
    parameters: Mapping[str, Any] = field(default_factory=dict)
    seed: int | None = None
    source: str = OWNED
    """Whose lists: ``owned``, ``published``, or a path to list files."""
    names: Sequence[str] = ()
    """The lists to read, by name; every list of the source when none is given."""

    def release(self, game: str) -> lists.Release:
        """Return a game's release in the build read."""
        return lists.release(game, self.build_id, root=self.root)

    def rows(self, dataset: str, table: str) -> list[dict[str, Any]]:
        """Return every row of one of a dataset's tables in the build read."""
        return build.rows(self.build_id, dataset, table, root=self.root)

    def lists(self, game: str | None = None) -> list[lists.Kept]:
        """Return the lists the analysis reads, of one game when one is given.

        Raises:
            Refused: A list named is not among the source's.
        """
        try:
            found = lists.chosen(
                self.source, self.build_id, root=self.root, names=self.names
            )
        except lists.NotChosen as e:
            raise Refused(str(e)) from e
        return [each for each in found if game is None or each.game == game]


@dataclass(frozen=True)
class Analysis:
    """One analysis: its name, what it answers, reads, and takes, and its function."""

    name: str
    summary: str
    datasets: Sequence[str]
    run: Callable[[Context], Report]
    parameters: Sequence[Parameter] = ()
    seeded: bool = False
    """Whether it draws at random, and so is given a seed."""


@dataclass(frozen=True)
class Performed:
    """A run done: its folder, its id, and its report."""

    folder: Path
    run_id: str
    report: Report


def analysis(name: str) -> Analysis:
    """Return an analysis by its name.

    Raises:
        Refused: There is no analysis of that name.
    """
    if name not in ANALYSES:
        raise Refused(
            f"there is no analysis {name!r}; there are {', '.join(sorted(ANALYSES))}"
        )
    found: Analysis = importlib.import_module(ANALYSES[name]).ANALYSIS
    return found


def _values(held: Analysis, given: Mapping[str, str]) -> dict[str, Any]:
    """Return the analysis's parameters: its defaults, with the values given.

    Each value given is read as its parameter's kind.
    """
    known = {each.name: each for each in held.parameters}
    unknown = sorted(set(given) - set(known))
    if unknown:
        names = ", ".join(sorted(known)) or "none"
        raise Refused(
            f"{held.name} takes no parameter {', '.join(unknown)}; it takes {names}"
        )
    values = {name: each.default for name, each in known.items()}
    for name, text in given.items():
        kind = known[name].kind
        try:
            values[name] = (
                text.lower() in ("1", "true", "yes") if kind is bool else kind(text)
            )
        except ValueError as e:
            raise Refused(
                f"{name} is a {kind.__name__}, and {text!r} is not one"
            ) from e
    return values


def _inputs(held: Analysis, context: Context) -> list[run_record.Input]:
    """Return each dataset read and each list file read.

    A dataset is named by its build's manifest, a list file by its own digest.
    """
    found = []
    for dataset in held.datasets:
        which = (
            build.current(dataset, root=context.root)
            if context.build_id == build.CURRENT
            else context.build_id
        )
        manifest = files.layout(context.root).builds / str(which) / "manifest.json"
        if which is not None and manifest.is_file():
            found.append(
                run_record.Input(
                    f"{dataset} build {which}", hashing.sha256(manifest), str(which)
                )
            )
    if context.source not in (OWNED, PUBLISHED):
        path = Path(context.source).expanduser()
        read = sorted(path.rglob("*")) if path.is_dir() else [path]
        found += [
            run_record.Input(str(each), hashing.sha256(each), kind="File")
            for each in read
            if each.is_file() and each.suffix in (".md", ".txt")
        ]
    return found


def perform(
    name: str,
    *,
    build_id: str = build.CURRENT,
    root: Path | None = None,
    source: str = OWNED,
    names: Sequence[str] = (),
    parameters: Mapping[str, str] | None = None,
    seed: int | None = None,
    out: Path | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Performed:
    """Run an analysis, write its report and its run record, and return where.

    Args:
        name: The analysis.
        build_id: The build read; the one each dataset is read from now when not given.
        root: The data directory; the one in use when not given.
        source: Whose lists: ``owned``, ``published``, or a path to list files.
        names: The lists to read, by name; all of the source's when none is given.
        parameters: The analysis's parameters, as text, by name.
        seed: The seed of an analysis that draws at random; one is drawn and recorded
            when not given.
        out: The folder to write to, which must be empty or new; one under the data
            directory's ``analyses`` when not given.
        clock: The clock the run is timed by.

    Raises:
        Refused: The analysis does not exist, a parameter is not one it takes, or the
            folder holds files.
    """
    held = analysis(name)
    started = clock()
    folder = out or files.layout(root).analyses / name / times.stamp(started).replace(
        ":", ""
    )
    if folder.exists() and any(folder.iterdir()):
        raise Refused(
            f"{folder} already holds files; an analysis writes into a folder of its own"
        )
    if held.seeded and seed is None:
        seed = secrets.randbits(32)
    context = Context(
        build_id, root, _values(held, parameters or {}), seed, source, tuple(names)
    )
    made = held.run(context)
    reporting.write(made, folder)
    record = run_record.Run(
        name=f"riffle analysis {name}",
        description=held.summary,
        license=LICENSE,
        software=run_record.Software("riffle", version(), manifests.commit()),
        started=started,
        ended=clock(),
        platform=run_record.this_platform(),
        inputs=[*_inputs(held, context), *made.inputs],
        parameters={
            **context.parameters,
            "lists": source,
            "names": list(names),
            **made.parameters,
        },
        seed=seed if held.seeded else None,
        generator=made.generator,
    )
    return Performed(folder, run_record.write(record, folder, root), made)
