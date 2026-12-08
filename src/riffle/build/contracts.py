"""A table's schema as readers without dbt take it: an Arrow schema, written as JSON.

A table's contract is what the dbt project declares for it: its columns, their types,
which of them must have a value, and whose value each is. ``schema`` turns that into the
Arrow schema every build writes the table with, and ``document`` writes an Arrow schema
as JSON, in the form Arrow's own tools exchange schemas in. One file a table is kept in
the repository's ``contracts/tables`` folder, written by ``write``; ``drift`` says where
the files and the project have come apart, so the two cannot differ unnoticed. Neither
ever writes or expects the schema of a table that may not be released, so the private
dataset's never reaches the repository, whatever list of tables either is given.

The schema's metadata names the table, its dataset, its key, and its ``schema_version``,
and for a table whose rows come from several sources, ``sourced_by``, the column naming
each row's source; each field's metadata carries ``origin``: ``riffle`` for a value
Riffle derives or curates, or the source the value is taken from.
"""

import json
import re
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import pyarrow as pa

from riffle.build.project import Model
from riffle.common import files
from riffle.common.errors import RiffleError

TABLES = "tables"
MEMBER = "element"
SIMPLE = {
    "varchar": pa.string(),
    "boolean": pa.bool_(),
    "smallint": pa.int16(),
    "integer": pa.int32(),
    "bigint": pa.int64(),
    "float": pa.float32(),
    "double": pa.float64(),
    "date": pa.date32(),
    # Every time is UTC; the database keeps it without a zone, and a file says the zone.
    "timestamp": pa.timestamp("us", tz="UTC"),
}
DECIMAL = re.compile(r"decimal\((\d+),\s*(\d+)\)")
LISTED = re.compile(r"(.+)\[(\d*)\]")
MAPPED = re.compile(r"map\((\w+),\s*(.+)\)")
FLOATS = {"HALF": "HALF", "FLOAT": "SINGLE", "DOUBLE": "DOUBLE"}


class Unknown(RiffleError):
    """A contract names a type this module has no Arrow type for."""


def arrow(kind: str) -> pa.DataType:
    """Return the Arrow type of a column type as the project writes it.

    Raises:
        Unknown: The type is not one a released table may have.
    """
    kind = kind.strip().lower()
    if kind in SIMPLE:
        return SIMPLE[kind]
    if decimal := DECIMAL.fullmatch(kind):
        return pa.decimal128(int(decimal[1]), int(decimal[2]))
    if mapped := MAPPED.fullmatch(kind):
        return pa.map_(arrow(mapped[1]), arrow(mapped[2]))
    if listed := LISTED.fullmatch(kind):
        # A list's member has the name Parquet gives it, so a file read back has this
        # very type.
        return pa.list_(
            pa.field(MEMBER, arrow(listed[1])), int(listed[2]) if listed[2] else -1
        )
    raise Unknown(
        f"a released table cannot have a column of type {kind}: it has no Arrow type "
        "here"
    )


def schema(model: Model) -> pa.Schema:
    """Return the Arrow schema a released table is written with."""
    fields = [
        pa.field(
            column.name,
            arrow(column.type),
            nullable=not column.required,
            metadata={"origin": column.origin}
            | ({"description": column.description} if column.description else {}),
        )
        for column in model.columns
    ]
    said = {
        "dataset": model.dataset,
        "table": model.table,
        "key": json.dumps(list(model.key)),
        "schema_version": str(model.schema_version),
    }
    said |= {"description": model.description} if model.description else {}
    said |= {"sourced_by": model.sourced_by} if model.sourced_by else {}
    return pa.schema(fields, metadata=said)


def _metadata(held: dict[bytes, bytes] | None) -> list[dict[str, str]]:
    return [
        {"key": key.decode(), "value": value.decode()}
        for key, value in sorted((held or {}).items())
    ]


def _type(kind: pa.DataType) -> dict[str, Any]:
    """Write an Arrow type as Arrow's JSON form names it."""
    if pa.types.is_string(kind) or pa.types.is_large_string(kind):
        return {"name": "utf8"}
    if pa.types.is_boolean(kind):
        return {"name": "bool"}
    if pa.types.is_integer(kind):
        return {
            "name": "int",
            "bitWidth": kind.bit_width,
            "isSigned": pa.types.is_signed_integer(kind),
        }
    if pa.types.is_floating(kind):
        return {"name": "floatingpoint", "precision": FLOATS[str(kind).upper()]}
    if pa.types.is_date32(kind):
        return {"name": "date", "unit": "DAY"}
    if pa.types.is_timestamp(kind) and kind.unit == "us":
        return {"name": "timestamp", "unit": "MICROSECOND"} | (
            {"timezone": kind.tz} if kind.tz else {}
        )
    if pa.types.is_decimal(kind):
        return {
            "name": "decimal",
            "precision": kind.precision,
            "scale": kind.scale,
            "bitWidth": kind.bit_width,
        }
    if pa.types.is_map(kind):
        return {"name": "map", "keysSorted": kind.keys_sorted}
    if pa.types.is_fixed_size_list(kind):
        return {"name": "fixedsizelist", "listSize": kind.list_size}
    if pa.types.is_list(kind) or pa.types.is_large_list(kind):
        return {"name": "list"}
    raise Unknown(f"an Arrow {kind} has no place in a table's schema file")


def _children(kind: pa.DataType) -> list[dict[str, Any]]:
    """Write the fields inside a list or map, by the names Arrow's JSON form gives them.

    A list's member is named item, and a map's entries are a struct of a key that is
    never empty and a value, whatever the writer called them.
    """
    if pa.types.is_map(kind):
        entries = {
            "name": "entries",
            "nullable": False,
            "type": {"name": "struct"},
            "children": [
                _field(pa.field("key", kind.key_type, nullable=False)),
                _field(pa.field("value", kind.item_type)),
            ],
            "metadata": [],
        }
        return [entries]
    if (
        pa.types.is_list(kind)
        or pa.types.is_large_list(kind)
        or pa.types.is_fixed_size_list(kind)
    ):
        return [_field(kind.value_field.with_name("item").with_nullable(True))]
    return []


def _field(field: pa.Field) -> dict[str, Any]:
    return {
        "name": field.name,
        "nullable": field.nullable,
        "type": _type(field.type),
        "children": _children(field.type),
        "metadata": _metadata(field.metadata),
    }


def document(held: pa.Schema) -> dict[str, Any]:
    """Write an Arrow schema as JSON."""
    return {
        "fields": [_field(field) for field in held],
        "metadata": _metadata(held.metadata),
    }


def _tables(folder: Path | None) -> Path:
    return (files.CONTRACTS if folder is None else folder) / TABLES


def path(model: Model, folder: Path | None = None) -> Path:
    """Return where a table's schema file is kept.

    It is under the repository's own folder when no folder is given.
    """
    return _tables(folder) / f"{model.dataset}.{model.table}.json"


def _expected(
    models: Sequence[Model], folder: Path | None
) -> dict[Path, dict[str, Any]]:
    """Return each schema file the releasable tables should have, and what it says."""
    return {
        path(model, folder): document(schema(model))
        for model in models
        if model.released
    }


def write(models: Sequence[Model], folder: Path | None = None) -> list[Path]:
    """Write each released table's schema file and remove any of a table now gone."""
    kept = _expected(models, folder)
    for each, said in kept.items():
        files.write_json(each, said)
    for stale in sorted(set(_tables(folder).glob("*.json")) - set(kept)):
        stale.unlink()
    return sorted(kept)


def drift(models: Sequence[Model], folder: Path | None = None) -> list[str]:
    """Say where the schema files differ from what the project declares.

    Nothing is said when they agree.
    """
    wrong = []
    expected = _expected(models, folder)
    for each, said in sorted(expected.items()):
        found = files.read_json(each)
        if found is None:
            wrong.append(f"{each.name} is missing")
        elif found != said:
            wrong.append(f"{each.name} is not what the project declares")
    extra = set(_tables(folder).glob("*.json")) - set(expected)
    return wrong + [f"{each.name} is the schema of no table" for each in sorted(extra)]
