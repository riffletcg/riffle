"""The package's dbt project: what it declares, and the one way dbt is run over it.

The project in ``transform/`` says everything about the tables: each feed a staging
model reads and the shape it expects there, each model, and for a table a build keeps
its dataset, its key, its columns, and its tests. ``read`` asks dbt for all of that
once, so no other module reads a file of the project; ``run`` builds the models and
``tested`` runs the tests, each in process through dbt's own runner. A table of the
private dataset is kept and never released: ``released`` cannot return one, whatever it
is asked.
"""

import json
import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from functools import cached_property
from pathlib import Path
from typing import Any

from riffle.common import hashing
from riffle.common.errors import RiffleError

TRANSFORM = Path(__file__).with_name("transform")
NAME = "riffle"
THREADS = 1
"""Every query runs on one thread, so a floating-point sum adds in one order."""
GAME = "game:"
CAPABILITY = "capability:"
RIFFLE = "riffle"
"""The origin of a value Riffle derives or curates."""
PRIVATE = "private"
"""The owner's own dataset, which is never released.

It is built alone, from his files and the build served now."""
NAME_COLUMN = "key"
"""The column of a row's name, in a feed whose rows are a record of rows by name."""
ROWS = re.compile(r"\$(?:\.(?P<key>\w+))?(?P<each>\[\*\]|\.\*)")


class Failed(RiffleError):
    """The transformation could not run, or a model did not build; no build is kept."""


@dataclass(frozen=True)
class Column:
    """One column, as the project declares it."""

    name: str
    type: str
    """The column's type, as DuckDB writes it."""
    required: bool
    origin: str
    """Whose value it is: ``riffle``, or the source it is taken from."""
    description: str = ""


@dataclass(frozen=True)
class Feed:
    """A feed a staging model reads, at one version of its shape.

    Attributes:
        source: The source.
        table: The name the staging model reads it by, which ends in the shape's
            version.
        feed: The feeds it covers, as a pattern a feed's whole name matches.
        version: The version of the shape; a capture fits the newest version it can.
        rows: Where the rows are in the payload: ``$[*]`` for a list or a line each,
            ``$.key[*]`` for a list under a key, and ``$.key.*`` for a record of rows by
            name, whose names a column named ``key`` holds where the feed declares one.
        columns: What is read of each row.
    """

    source: str
    table: str
    feed: re.Pattern[str]
    version: int
    rows: str
    columns: tuple[Column, ...]

    @cached_property
    def parser(self) -> str:
        """Return the parser's name, which changes whenever what it reads does."""
        read = [self.rows, *((column.name, column.type) for column in self.columns)]
        return f"{self.table}-{hashing.sha256(hashing.canonical(read))[:12]}"

    def covers(self, source: str, feed: str) -> bool:
        """Say whether a feed of a source is one this table reads."""
        return source == self.source and self.feed.fullmatch(feed) is not None


@dataclass(frozen=True)
class Model:
    """A model of the project; a table a build keeps when it has a dataset.

    Attributes:
        name: The model's name, which is the table's unless ``alias`` says otherwise.
        id: dbt's own id for the model.
        game: The game whose model it is; empty for one every game shares.
        capability: The capability of that game it belongs to.
        dataset: The dataset a build keeps it in; empty for a model a build does not
            keep.
        key: The columns that name a row.
        schema_version: The version of the table's schema.
        columns: The table's columns, in order.
        alias: The released table's name, where it is not the model's because two
            datasets each have a table of that name.
        sourced_by: The column that names, on each row, the source the row is read from,
            for a table whose rows come from several sources; empty for any other.
    """

    name: str
    id: str
    game: str
    capability: str
    dataset: str
    key: tuple[str, ...]
    schema_version: int
    columns: tuple[Column, ...]
    description: str = ""
    alias: str = ""
    sourced_by: str = ""

    @property
    def table(self) -> str:
        """Return the table's name: the model's, unless its alias is."""
        return self.alias or self.name

    @property
    def released(self) -> bool:
        """Return whether the table may be released: it is kept, and not the owner's."""
        return bool(self.dataset) and self.dataset != PRIVATE


@dataclass(frozen=True)
class Check:
    """A test of the project: its quality gate, and the tables it guards."""

    id: str
    name: str
    gate: str
    datasets: tuple[str, ...]


def _tagged(tags: Sequence[str], prefix: str) -> str:
    return next(
        (tag.removeprefix(prefix) for tag in tags if tag.startswith(prefix)), ""
    )


def _columns(declared: Mapping[str, Any]) -> tuple[Column, ...]:
    return tuple(
        Column(
            name=name,
            type=column.data_type or "",
            required=bool(column.meta.get("required"))
            or any(
                constraint.type == "not_null"
                for constraint in getattr(column, "constraints", ())
            ),
            origin=str(column.meta.get("origin", RIFFLE)),
            description=column.description,
        )
        for name, column in declared.items()
    )


class Project:
    """What the dbt project declares, read from dbt's own manifest of it."""

    def __init__(self, manifest: Any) -> None:
        """Read a project from the manifest dbt wrote of it."""
        self._manifest = manifest

    @cached_property
    def feeds(self) -> tuple[Feed, ...]:
        """Return every feed a staging model reads, the newest shape of each first.

        A source is a feed when it says which feed's captures it holds; the project's
        other sources are what the build loads beside the captures.
        """
        found = [
            Feed(
                source=source.source_name,
                table=source.name,
                feed=re.compile(source.meta["feed"]),
                version=int(source.meta["version"]),
                rows=source.meta["rows"],
                columns=_columns(source.columns),
            )
            for source in self._manifest.sources.values()
            if "feed" in source.meta
        ]
        for feed in found:
            if not ROWS.fullmatch(feed.rows):
                raise Failed(
                    f"{feed.source}.{feed.table} says its rows are at {feed.rows!r}, "
                    "which is no place"
                )
        return tuple(
            sorted(
                found, key=lambda feed: (feed.source, feed.feed.pattern, -feed.version)
            )
        )

    @cached_property
    def models(self) -> tuple[Model, ...]:
        """Return every model, by name."""
        found = [
            Model(
                name=node.name,
                id=node.unique_id,
                game=_tagged(node.tags, GAME),
                capability=_tagged(node.tags, CAPABILITY),
                dataset=str(node.config.meta.get("dataset", "")),
                key=tuple(node.config.meta.get("key", ())),
                schema_version=int(node.config.meta.get("schema_version", 0)),
                columns=_columns(node.columns),
                description=node.description,
                alias=str(node.config.meta.get("table", "")),
                sourced_by=str(node.config.meta.get("sourced_by", "")),
            )
            for node in self._manifest.nodes.values()
            if node.resource_type == "model"
        ]
        return tuple(sorted(found, key=lambda model: model.name))

    def tables(self, left_out: Sequence[str] = ()) -> tuple[Model, ...]:
        """Return every table a build keeps, less the models left out.

        The private dataset's tables are included.
        """
        kept = [
            model
            for model in self.models
            if model.dataset and model.name not in left_out
        ]
        return tuple(sorted(kept, key=lambda model: (model.dataset, model.name)))

    def released(self, left_out: Sequence[str] = ()) -> tuple[Model, ...]:
        """Return the tables a release may hold: never the private dataset's."""
        return tuple(model for model in self.tables(left_out) if model.released)

    def _datasets(self, node: str, guarded: Mapping[str, str]) -> set[str]:
        """Return the datasets a node guards, itself or through a model reading it."""
        found: set[str] = set()
        seen: set[str] = set()
        waiting = [node]
        while waiting:
            at = waiting.pop()
            if at not in seen:
                seen.add(at)
                if guarded.get(at):
                    found.add(guarded[at])
                waiting += [
                    child
                    for child in self._manifest.child_map.get(at, ())
                    if child in guarded
                ]
        return found

    @cached_property
    def checks(self) -> Mapping[str, Check]:
        """Return every test by dbt's id for it.

        A test guards the datasets of the tables it reads and of every table built from
        them, so a wrong row in a staging model holds each dataset the row would reach.
        A model that is not released and reports on a dataset, as the count of matched
        ids does, says which in its ``guards``, and a test of it guards that dataset.
        """
        guarded = {
            node.unique_id: str(
                node.config.meta.get("dataset") or node.config.meta.get("guards", "")
            )
            for node in self._manifest.nodes.values()
            if node.resource_type == "model"
        }
        found = {}
        for node in self._manifest.nodes.values():
            if node.resource_type == "test":
                datasets: set[str] = set()
                for parent in node.depends_on.nodes:
                    datasets |= self._datasets(parent, guarded)
                gate = str(node.config.meta.get("gate", ""))
                found[node.unique_id] = Check(
                    node.unique_id, node.name, gate, tuple(sorted(datasets))
                )
        return found


def _invoke(
    command: str,
    scratch: Path,
    database: Path,
    variables: Mapping[str, Any],
    *more: str,
) -> Any:
    """Run one dbt command over the project and return what dbt gives back.

    Raises:
        Failed: dbt could not run the command at all.
    """
    # dbt takes seconds to import, and only a build needs it.
    from dbt.cli.main import dbtRunner

    scratch.mkdir(parents=True, exist_ok=True)
    settings = {"threads": THREADS, "TimeZone": "UTC"}
    profile = {
        "type": "duckdb",
        "path": str(database),
        "threads": THREADS,
        "settings": settings,
    }
    # JSON is YAML, and it quotes a path whatever the path holds.
    profiles = json.dumps({NAME: {"target": "build", "outputs": {"build": profile}}})
    (scratch / "profiles.yml").write_text(profiles, encoding="utf-8")
    done = dbtRunner().invoke(
        [
            command,
            "--project-dir",
            str(TRANSFORM),
            "--profiles-dir",
            str(scratch),
            "--target-path",
            str(scratch / "target"),
            "--log-path",
            str(scratch / "logs"),
            "--vars",
            json.dumps(variables),
            "--log-level",
            "none",
            "--log-level-file",
            "none",
            "--no-send-anonymous-usage-stats",
            *more,
        ]
    )
    if done.exception is not None:
        raise Failed(f"dbt could not {command} the transformation: {done.exception}")
    return done.result


def read(scratch: Path, variables: Mapping[str, Any] | None = None) -> Project:
    """Read what the project declares.

    Args:
        scratch: A folder dbt may write its own files in.
        variables: The project's variables; its defaults when not given.
    """
    return Project(_invoke("parse", scratch, scratch / "none.duckdb", variables or {}))


@dataclass(frozen=True)
class Chosen:
    """The models a command runs: the ones selected, or all, without those left out."""

    select: tuple[str, ...] = ()
    exclude: tuple[str, ...] = ()

    def arguments(self) -> list[str]:
        """Return the selection as dbt's arguments."""
        return [
            *(["--select", *self.select] if self.select else []),
            *(["--exclude", *self.exclude] if self.exclude else []),
        ]


EVERY = Chosen()
"""Every model of the project."""


def run(
    scratch: Path, database: Path, variables: Mapping[str, Any], chosen: Chosen = EVERY
) -> None:
    """Build the models chosen; a model that breaks its contract stops here.

    Raises:
        Failed: A model did not build.
    """
    results = _invoke("run", scratch, database, variables, *chosen.arguments()).results
    wrong = [
        f"{each.node.name}: {each.message}"
        for each in results
        if each.status != "success"
    ]
    if wrong:
        raise Failed("the transformation did not build: " + "; ".join(wrong))


@dataclass(frozen=True)
class Result:
    """How one test came out, and the rows it found.

    The outcome is ``pass``, ``warn``, ``fail``, or ``error``.
    """

    id: str
    status: str
    failures: int
    message: str


def tested(
    scratch: Path,
    database: Path,
    variables: Mapping[str, Any],
    chosen: Chosen = EVERY,  # noqa: PT028
) -> tuple[Result, ...]:
    """Run every test of the models chosen, and return how each came out."""
    results = _invoke("test", scratch, database, variables, *chosen.arguments()).results
    return tuple(
        Result(
            each.node.unique_id,
            str(each.status),
            int(each.failures or 0),
            each.message or "",
        )
        for each in sorted(results, key=lambda each: each.node.unique_id)
    )
