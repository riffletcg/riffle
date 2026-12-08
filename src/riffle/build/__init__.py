"""The build: tables anyone can query, made from captures by code at a version.

    parse(captures)
        parse each capture once, into rows a staging model reads
    build(datasets)
        choose the captures, build the tables, judge them, keep them
    verify(build_id)
        make a kept build again and compare the two
    read(build_id, dataset, table)
        one table of a build, as an Arrow table
    rows(build_id, dataset, table)
        the same table as its rows
    current(dataset)
        the build a dataset is read from now
    served()
        the same for every dataset
    builds()
        the builds kept
    manifest(build_id)
        what a build read, what ran it, and what it made

``build`` is the one way a build starts. It runs the dbt project in ``transform/`` on
DuckDB through dbt's own runner, writes each table as Parquet under ``builds/<id>/`` so
that the same inputs give the same bytes, and moves ``builds/current`` once, to the
tables of each dataset whose quality gates passed. ``identity`` derives the ids,
``registry`` says which game declares which capability, and ``contracts`` writes each
table's schema for readers that do not use dbt.

``status``, ``statuses``, and ``compare`` read the legality table and set it beside the
answers of the system it replaces.
"""

from riffle.build import contracts, identity, registry
from riffle.build.driver import (
    CURRENT,
    Build,
    Unknown,
    Verified,
    build,
    builds,
    current,
    declared,
    manifest,
    parse,
    read,
    rows,
    served,
    verify,
    where,
)
from riffle.build.export import Table
from riffle.build.inputs import NoInput, chosen
from riffle.build.legality import (
    UNKNOWN,
    Answer,
    Comparison,
    answers,
    compare,
    squeezed,
    status,
    statuses,
)
from riffle.build.parsing import Parsed, ShapeChanged, notices
from riffle.build.project import PRIVATE, Failed
from riffle.build.quality import Finding, Judged
from riffle.build.registry import Undeclared

__all__ = [
    "CURRENT",
    "PRIVATE",
    "UNKNOWN",
    "Answer",
    "Build",
    "Comparison",
    "Failed",
    "Finding",
    "Judged",
    "NoInput",
    "Parsed",
    "ShapeChanged",
    "Table",
    "Undeclared",
    "Unknown",
    "Verified",
    "answers",
    "build",
    "builds",
    "chosen",
    "compare",
    "contracts",
    "current",
    "declared",
    "identity",
    "manifest",
    "notices",
    "parse",
    "read",
    "registry",
    "rows",
    "served",
    "squeezed",
    "status",
    "statuses",
    "verify",
    "where",
]
