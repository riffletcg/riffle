"""What changed from one release of a dataset to the next, as data and as prose.

Rows are matched by each table's key. A key is added, retired (its row now carries a
``retired_at``; it is kept, never removed), removed (gone, which only a rights decision
does), or changed, with the columns that changed. A row seen again in a later capture is
not a change, so ``last_seen`` and ``updated_at``, which only say when a row was last
seen and last changed, are not compared.

Each change has a reason class: ``schema`` when a column it touches was added or changed
in the schema; ``world`` when the captures of the sources that feed the table differ
between the two releases, since a source changed something (an erratum, a ban, a price);
and ``correction`` when the same captures gave a different row, since curation or code
did. Lineage is known per table, not per row, so the class is the table's: a table whose
inputs changed classes every change ``world``.

``CHANGELOG.md`` says the same in prose, grouped as Keep a Changelog groups its entries:
Added, Changed, Fixed (the corrections), Removed, and Deprecated.
"""

import json
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import pyarrow.parquet as pq

from riffle.common.hashing import plain
from riffle.common.words import count
from riffle.releases import versions

SEEN = frozenset({"last_seen", "updated_at"})
RETIRED = "retired_at"
WORLD = "world"
CORRECTION = "correction"
SCHEMA = "schema"


def key(schema: Mapping[str, Any]) -> list[str]:
    """Return a table's key, from the metadata of its schema document."""
    held = next(
        (each["value"] for each in schema.get("metadata", ()) if each["key"] == "key"),
        "[]",
    )
    found: list[str] = json.loads(held)
    return found


def _rows(
    folder: Path, table: str, columns: Sequence[str]
) -> dict[tuple[Any, ...], dict[str, Any]]:
    rows = pq.read_table(folder / f"{table}.parquet").to_pylist()
    return {
        tuple(plain(row[name]) for name in columns): {
            k: plain(v) for k, v in row.items()
        }
        for row in rows
    }


def _inputs(manifest: Mapping[str, Any]) -> dict[str, tuple[Any, ...]]:
    return {
        each["source"]: (
            each["feeds"],
            each["first_stamp"],
            each["last_stamp"],
            each["captures"],
        )
        for each in manifest["inputs"]
    }


def _schema(folder: Path, table: str) -> dict[str, Any]:
    found: dict[str, Any] = json.loads(
        (folder / "schema" / f"{table}.json").read_text(encoding="utf-8")
    )
    return found


def difference(
    before: Path | None,
    after: Path,
    tables: Sequence[str],
    inputs: Mapping[str, Any],
    fed: Mapping[str, frozenset[str]],
) -> dict[str, Any]:
    """Compare a staged release's tables with the release before it.

    Args:
        before: The folder of the release before; none for a dataset's first.
        after: The folder the new release's tables and schemas are written in.
        tables: The new release's tables.
        inputs: The new release's manifest so far: its version-to-be and its inputs.
        fed: The sources that feed each table.
    """
    if before is None:
        return {
            "against": None,
            "tables": {},
            "tables_added": sorted(tables),
            "tables_removed": [],
        }
    held = json.loads((before / "manifest.json").read_text(encoding="utf-8"))
    old_tables = {each["table"] for each in held["tables"]}
    old_inputs, new_inputs = _inputs(held), _inputs(inputs)
    found = {}
    for table in sorted(set(tables) & old_tables):
        old_schema, new_schema = _schema(before, table), _schema(after, table)
        kind, said = versions.changes(old_schema, new_schema)
        touched = {
            sentence.split()[1] for sentence in said if sentence.startswith("column ")
        }
        world = any(
            old_inputs.get(source) != new_inputs.get(source)
            for source in fed.get(table, ())
        )
        columns = key(new_schema)
        old, new = _rows(before, table, columns), _rows(after, table, columns)
        changed, retired = [], []
        for each in sorted(old.keys() & new.keys(), key=repr):
            differing = sorted(
                name
                for name in new[each].keys() | old[each].keys()
                if name not in SEEN and old[each].get(name) != new[each].get(name)
            )
            if differing == [RETIRED] and old[each].get(RETIRED) is None:
                retired.append(list(each))
            elif differing:
                reason = (
                    SCHEMA
                    if touched & set(differing)
                    else WORLD
                    if world
                    else CORRECTION
                )
                changed.append(
                    {"key": list(each), "columns": differing, "reason": reason}
                )
        found[table] = {
            "key": columns,
            "schema": {"class": kind, "changes": said},
            "added": sorted((list(each) for each in new.keys() - old.keys()), key=repr),
            "retired": retired,
            "removed": sorted(
                (list(each) for each in old.keys() - new.keys()), key=repr
            ),
            "changed": changed,
        }
    return {
        "against": held["version"],
        "tables": found,
        "tables_added": sorted(set(tables) - old_tables),
        "tables_removed": sorted(old_tables - set(tables)),
    }


def breaking(diff: Mapping[str, Any]) -> bool:
    """Say whether a difference breaks a reader.

    One does when it removes a table or is a breaking schema change.
    """
    classes = {each["schema"]["class"] for each in diff["tables"].values()}
    return bool(diff["tables_removed"]) or versions.BREAKING in classes


def _entries(table: str, held: Mapping[str, Any]) -> list[tuple[str, str]]:
    """Return one table's changelog entries, each with the group it goes under."""
    world = sum(1 for each in held["changed"] if each["reason"] != CORRECTION)
    found = [
        (
            "Removed"
            if "removed" in sentence
            else "Added"
            if "added" in sentence
            else "Changed",
            f"- `{table}`: {sentence} ({held['schema']['class']}).",
        )
        for sentence in held["schema"]["changes"]
    ]
    counted = (
        ("Added", len(held["added"]), "{}."),
        ("Changed", world, "{} changed at their source."),
        ("Fixed", len(held["changed"]) - world, "{} corrected."),
        ("Deprecated", len(held["retired"]), "{} retired, and kept."),
    )
    found += [
        (group, f"- `{table}`: " + said.format(count(number, "row")))
        for group, number, said in counted
        if number
    ]
    if held["removed"]:
        found.append(
            (
                "Removed",
                f"- `{table}`: {len(held['removed'])} rows withheld by a rights "
                "decision.",
            )
        )
    return found


def changelog(diff: Mapping[str, Any], dataset: str, version: str) -> list[str]:
    """Return the changelog's entries, as Markdown lines under their group headings."""
    groups: dict[str, list[str]] = {
        name: [] for name in ("Added", "Changed", "Fixed", "Removed", "Deprecated")
    }
    groups["Added"] += [
        f"- Table `{table}`." for table in diff["tables_added"] if diff["against"]
    ]
    groups["Removed"] += [f"- Table `{table}`." for table in diff["tables_removed"]]
    for table, held in diff["tables"].items():
        for group, entry in _entries(table, held):
            groups[group].append(entry)
    lines = [f"## {dataset} {version}", ""]
    if not diff["against"]:
        return [*lines, "The first version: every table is new."]
    lines.append(f"Against {diff['against']}.")
    for name, entries in groups.items():
        if entries:
            lines += ["", f"### {name}", "", *entries]
    if len(lines) == 3:
        lines += ["", "No row and no schema changed."]
    return lines
