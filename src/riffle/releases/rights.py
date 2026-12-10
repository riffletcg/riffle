"""The rights gate: which of a dataset's tables may be released, shown, or neither.

It decides by the tables' sources.

A table is fed by the sources its build read it from: the dbt models it is made from
lead back to each source's captures, and the build keeps dbt's manifest beside its
tables. Each source's row in the private rights register says what its terms allow, for
every dataset or for one:

    source = "scryfall"
    id = "scryfall-2026-11-04"
        the row's id, which a manifest names
    redistribute = "yes"
        may its data be redistributed in a release
    show = "yes"
        may the service show it without redistributing it
    internal = false
        is it kept internal: in no release, and named nowhere
    attribution = "..."
        the notice its terms ask for, and attribution_url
    used_under = "..."
        the terms or policy its material is used under
    notices = ["..."]
        further notices its material carries, such as a publisher's
    public = "yes"
        are its captures public files anyone can fetch
    text_released = false
        may a release hold the text of its rules documents (texts.py)
    [datasets.metagame]
        any of the above, for one dataset only
    internal = true

A table every source of which may be redistributed is released; one with a source that
may only be shown goes to the private channel; one fed by a source kept internal is left
out and that source named nowhere; and one fed by a source whose terms allow neither, or
that has no row, is refused, naming the source. A table fed by no source, made from
Riffle's own curation alone, needs no permission. Without a register, every source lacks
a row.
"""

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from functools import cache
from typing import Any

RELEASE = "release"
SHOW = "show"
INTERNAL = "internal"
OWN = frozenset({"build", "curation"})
"""The dbt project's own inputs: Riffle's, loaded by the build beside the captures."""


def row(
    register: Mapping[str, Mapping[str, Any]], source: str, dataset: str
) -> dict[str, Any]:
    """Return a source's register row for one dataset; empty when it has none."""
    held = dict(register.get(source, {}))
    return held | dict(held.pop("datasets", {}).get(dataset, {}))


def permission(
    register: Mapping[str, Mapping[str, Any]], source: str, dataset: str
) -> str | None:
    """Return what a source's terms allow in a dataset.

    That is release, show, internal, or none.
    """
    held = row(register, source, dataset)
    if held.get("internal") is True:
        return INTERNAL
    if held.get("redistribute") == "yes":
        return RELEASE
    if held.get("show") == "yes":
        return SHOW
    return None


def lineage(
    dbt: Mapping[str, Any] | None,
    dataset: str,
    tables: Sequence[str],
    inputs: Sequence[str],
) -> dict[str, frozenset[str]]:
    """Return the sources that feed each table, from dbt's manifest of the build.

    Args:
        dbt: dbt's manifest, kept with the build; without it, every input feeds every
            table.
        dataset: The dataset the tables are in.
        tables: The tables.
        inputs: The sources of every capture the build read.
    """
    if dbt is None:
        return {table: frozenset(inputs) for table in tables}
    parents: Mapping[str, Sequence[str]] = dbt["parent_map"]
    sources = dbt.get("sources", {})

    @cache
    def upstream(node: str) -> frozenset[str]:
        if node in sources:
            name = sources[node]["source_name"]
            return frozenset() if name in OWN else frozenset({name})
        return frozenset().union(
            *(upstream(parent) for parent in parents.get(node, ()))
        )

    models = {
        node["name"]: unique
        for unique, node in dbt["nodes"].items()
        if node["resource_type"] == "model"
        and node.get("config", {}).get("meta", {}).get("dataset") == dataset
    }
    return {
        table: upstream(models[table]) if table in models else frozenset(inputs)
        for table in tables
    }


@dataclass(frozen=True)
class Gate:
    """What the gate decided for each table of a dataset."""

    released: tuple[str, ...] = ()
    shown: tuple[str, ...] = ()
    """Tables a source lets Riffle show but not redistribute: the private channel's."""
    left_out: tuple[str, ...] = ()
    """Tables fed by an internal source; neither they nor it is named in any release."""
    refused: Mapping[str, tuple[str, ...]] = field(default_factory=dict)
    """Refused tables, each with the sources whose terms do not allow it."""
    decided: Mapping[str, str | None] = field(default_factory=dict)
    """What each source that feeds a table may do in this dataset."""


def judge(
    register: Mapping[str, Mapping[str, Any]],
    dataset: str,
    fed: Mapping[str, frozenset[str]],
) -> Gate:
    """Decide each dataset table from the register rows of the sources that feed it."""
    decided = {
        source: permission(register, source, dataset)
        for source in sorted(set().union(*fed.values()))
    }
    released, shown, left_out, refused = [], [], [], {}
    for table, sources in sorted(fed.items()):
        allowed = {decided[source] for source in sources}
        if INTERNAL in allowed:
            left_out.append(table)
        elif None in allowed:
            refused[table] = tuple(
                sorted(source for source in sources if decided[source] is None)
            )
        elif SHOW in allowed:
            shown.append(table)
        else:
            released.append(table)
    return Gate(tuple(released), tuple(shown), tuple(left_out), refused, decided)
