"""Parse each capture once, into rows a staging model reads, and watch its shape.

A capture's parsed form is one Parquet file at
``parsed/<source>/<parser>/<sha256>.parquet``: the rows of its payload, with the columns
the staging model for its feed reads, and in the file's own metadata the capture's
identity, the parser, and the shape. The file is keyed by the capture's SHA-256 and by
the parser, whose name changes whenever what is read changes, so a capture is read again
only when the reading is new. A parsed form can always be made again from its capture.
Two runs that parse one capture write the same file, each whole.

The shape of a payload is every field path its rows hold with the kind of value there
(text, a number, true or false), read over every row, or over a fixed sample of a
payload with more than a million rows. A record whose keys are names, not fields, counts
as one path, and so does a field kept as it comes. A capture fits the newest version of
its feed's shape whose required columns it has and whose columns are of the kinds read;
one that fits no version is refused, naming the fields in the way. ``notices`` says what
each capture's shape gained, lost, or changed against the capture before it, which no
test of a model can see: a test checks the columns a model reads, and this watches what
the source sends.
"""

import gzip
import json
import lzma
import zlib
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from functools import reduce
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Any

import duckdb
import pyarrow.parquet as pq

from riffle.build import payloads, sql
from riffle.build.project import NAME_COLUMN, ROWS, Feed
from riffle.captures import Capture, reading
from riffle.common import files, hashing, times
from riffle.common.errors import RiffleError, Unreadable

SAMPLED_ABOVE = 1_000_000
"""A payload with more rows than this has its shape read from this many of them."""
CHUNK = 1 << 20
LEAST_OBJECT = 1 << 24
PACKED = ((b"\x1f\x8b", gzip.open), (b"\xfd7zXZ\x00", lzma.open))
UNPACKING = (OSError, EOFError, lzma.LZMAError, zlib.error)
INTEGERS = ("tinyint", "smallint", "integer", "bigint", "hugeint")
NUMBERS = (*INTEGERS, *(f"u{each}" for each in INTEGERS), "float", "double", "decimal")
OBSERVED = {"VARCHAR": "text", "BOOLEAN": "boolean", "NULL": "null", "JSON": "mixed"}
WORDS = {
    "text": "text",
    "number": "a number",
    "boolean": "true or false",
    "mixed": "of several kinds",
    "any": "anything",
}
EACH, NAMED = "[]", "*"

Path_ = tuple[str, ...]
Tree = tuple[str, Any]
"""A declared type: a struct of fields, a list or map of a type, or a leaf of a kind."""


class ShapeChanged(RiffleError):
    """A capture's payload fits no version of the shape its staging models read."""


@dataclass(frozen=True)
class Parsed:
    """A parsed capture: where it is, which staging table reads it, and its shape."""

    capture: Capture
    table: str
    path: Path
    shape: str
    """The SHA-256 of the field paths and their kinds."""
    paths: Mapping[str, str]
    """Each field path the payload's rows hold, with the kind of value there."""


def _tree(kind: Any) -> Tree:
    """Read a DuckDB type as a tree of fields down to its leaves."""
    if str(kind) == "JSON":
        return "leaf", "any"
    if kind.id == "struct":
        return "struct", {name: _tree(child) for name, child in kind.children}
    if kind.id in ("list", "array"):
        return "list", _tree(kind.children[0][1])
    if kind.id == "map":
        return "map", _tree(dict(kind.children)["value"])
    if kind.id == "boolean":
        return "leaf", "boolean"
    return "leaf", "number" if kind.id in NUMBERS else "text"


def _declared(tree: Tree, at: Path_ = ()) -> dict[Path_, str]:
    """Return every leaf a declared type reads, by its path."""
    kind, inner = tree
    if kind == "struct":
        found: dict[Path_, str] = {}
        for name, below in inner.items():
            found |= _declared(below, (*at, name))
        return found
    if kind == "leaf":
        return {at: inner}
    return _declared(inner, (*at, EACH if kind == "list" else NAMED))


def _merged(one: Any, other: Any) -> Any:
    """Join two structures of JSON values into the one both fit."""
    if one == other or other in (None, "NULL"):
        return one
    if one in (None, "NULL"):
        return other
    if isinstance(one, dict) and isinstance(other, dict):
        return {name: _merged(one.get(name), other.get(name)) for name in one | other}
    if isinstance(one, list) and isinstance(other, list):
        return [_merged(one[0], other[0])]
    both = isinstance(one, str) and isinstance(other, str)
    return one if both and _kind(one) == _kind(other) else "JSON"


def _kind(leaf: str) -> str:
    return OBSERVED.get(leaf, "number")


def _observed(structure: Any, tree: Tree | None, at: Path_ = ()) -> dict[Path_, str]:
    """Return every leaf a payload's rows hold, by its path.

    Where the declared type is a map the keys are names, so they count as one path;
    where it is kept as it comes, whatever is inside counts as one leaf.
    """
    kind, inner = tree or ("", None)
    if (kind, inner) == ("leaf", "any") and structure != "NULL":
        return {at: "any"}
    if isinstance(structure, dict):
        if kind == "map":
            return _observed(
                reduce(_merged, structure.values(), "NULL"), inner, (*at, NAMED)
            )
        fields = (inner if kind == "struct" else None) or {}
        found: dict[Path_, str] = {}
        for name, below in structure.items():
            found |= _observed(below, fields.get(name), (*at, name))
        return found
    if isinstance(structure, list):
        return _observed(structure[0], inner if kind == "list" else None, (*at, EACH))
    return {at: _kind(structure)}


def _named(path: Path_) -> str:
    """Write a path as a person reads it: ``card_faces[].name``."""
    return ".".join(path).replace(f".{EACH}", EACH)


def _reads(wanted: str, found: str) -> bool:
    """Say whether a value of the kind found reads as the kind wanted without loss."""
    return (
        found == "null"
        or wanted in ("any", found)
        or (wanted == "text" and found != "any")
    )


def _problems(
    feed: Feed, declared: Mapping[Path_, str], observed: Mapping[Path_, str]
) -> list[str]:
    """Say what keeps a payload from reading as a feed's shape; nothing when it fits."""
    present = {path[0] for path in observed}
    wrong = [
        f"{column.name} is missing"
        for column in feed.columns
        if column.required and column.name not in present
    ]
    for path, wanted in declared.items():
        found = observed.get(path)
        above = next(
            (path[:n] for n in range(1, len(path)) if path[:n] in observed), None
        )
        if found is not None:
            if not _reads(wanted, found):
                wrong.append(
                    f"{_named(path)} is {WORDS[found]} where {WORDS[wanted]} is read"
                )
        elif above is not None:
            if observed[above] not in ("null", "any"):
                wrong.append(
                    f"{_named(above)} is {WORDS[observed[above]]} where a record or a "
                    "list is read"
                )
        elif any(other[: len(path)] == path for other in observed):
            wrong.append(
                f"{_named(path)} is a record or a list where {WORDS[wanted]} is read"
            )
    return list(dict.fromkeys(wrong))


def _unpacked(body: bytes, path: Path) -> None:
    """Write a payload where DuckDB reads it, unpacked when it came as gzip or xz.

    Raises:
        Unreadable: The payload does not unpack.
    """
    opener = next((opener for magic, opener in PACKED if body.startswith(magic)), None)
    if opener is None:
        path.write_bytes(body)
        return
    written = 0
    try:
        with opener(BytesIO(body)) as packed, path.open("wb") as out:
            while chunk := packed.read(CHUNK):
                written += len(chunk)
                if written > reading.MOST:
                    raise Unreadable(path, f"unpacks past {reading.MOST:,} bytes")
                out.write(chunk)
    except UNPACKING as e:
        raise Unreadable(path, f"does not unpack ({e})") from e


def _source(feed: Feed, payload: Path, form: str | None = None) -> tuple[str, str]:
    """Return what to select, and from where, to read a payload's rows.

    Args:
        feed: The feed, which says where the rows are and what is read of each.
        payload: The unpacked payload.
        form: The type every row is read as; the feed's columns when not given.
    """
    key, each = ROWS.fullmatch(feed.rows).group("key", "each")  # type: ignore[union-attr]
    size = max(LEAST_OBJECT, payload.stat().st_size + 1)
    fields = ", ".join(
        f"{sql.identifier(column.name)} {column.type}"
        for column in feed.columns
        if column.name != NAME_COLUMN
    )
    if key is None:
        columns = ", ".join(
            f"{sql.literal(column.name)}: {sql.literal(column.type)}"
            for column in feed.columns
        )
        if form is not None:
            objects = (
                f"read_json_objects({sql.literal(str(payload))}, format = 'auto', "
                f"maximum_object_size = {size})"
            )
            return "json", objects
        return (
            "*",
            f"read_json({sql.literal(str(payload))}, format = 'auto', columns = "
            f"{{{columns}}})",
        )
    row = form or f"struct({fields})"
    held = f"{row}[]" if each == "[*]" else f"map(varchar, {row})"
    read = (
        f"read_json({sql.literal(str(payload))}, format = 'auto', maximum_object_size "
        f"= {size}, columns = {{{sql.literal(key)}: {sql.literal(held)}}})"
    )
    if each == "[*]" or form is not None:
        rows = (
            sql.identifier(key)
            if each == "[*]"
            else f"map_values({sql.identifier(key)})"
        )
        return (
            "json" if form else "unnest(json)"
        ), f"(select unnest({rows}) as json from {read})"
    # A record of rows by name gives each row its name, where the feed reads one.
    named = any(column.name == NAME_COLUMN for column in feed.columns)
    return (
        "unnest(json.value)"
        + (f", json.key as {sql.identifier(NAME_COLUMN)}" if named else ""),
        f"(select unnest(map_entries({sql.identifier(key)})) as json from {read})",
    )


def _shape(
    database: duckdb.DuckDBPyConnection, feed: Feed, payload: Path, rows: int
) -> Any:
    """Return the one structure every payload row fits, as DuckDB describes JSON."""
    column, source = _source(feed, payload, "json")
    sample = (
        f" using sample reservoir({SAMPLED_ABOVE} rows) repeatable (1)"
        if rows > SAMPLED_ABOVE
        else ""
    )
    query = (
        f"select json_group_structure({column}) from (select {column} from "
        f"{source}{sample})"
    )
    (found,) = database.execute(query).fetchone() or (None,)
    return json.loads(found) if found else "NULL"


def _trees(database: duckdb.DuckDBPyConnection, feed: Feed) -> Tree:
    types = database.sql(
        "select " + ", ".join(f"null::{column.type}" for column in feed.columns)
    ).types
    return "struct", {
        column.name: _tree(kind)
        for column, kind in zip(feed.columns, types, strict=True)
    }


def _fitted(
    database: duckdb.DuckDBPyConnection,
    capture: Capture,
    versions: Sequence[Feed],
    payload: Path,
) -> tuple[Feed, dict[Path_, str]]:
    """Pick the newest version of a feed's shape that a payload fits.

    Raises:
        ShapeChanged: It fits none.
    """
    column, source = _source(versions[0], payload, "json")
    (rows,) = database.execute(
        f"select count(*) from (select {column} from {source})"
    ).fetchone() or (0,)
    structure = _shape(database, versions[0], payload, rows)
    refused = []
    for feed in versions:
        tree = _trees(database, feed)
        observed = _observed(structure, tree) if structure != "NULL" else {}
        wrong = _problems(feed, _declared(tree), observed) if rows else []
        if not wrong:
            return feed, observed
        refused.append(f"{feed.table}: {'; '.join(wrong)}")
    raise ShapeChanged(
        f"the capture of {capture.source} {capture.feed} made "
        f"{times.stamp(capture.stamp)} (sha256 {capture.sha256}) has a shape no "
        f"staging model reads. {'. '.join(refused)}. Add a version of the staging "
        "model for the new shape, or set the capture aside in curation."
    )


def _written(parsed: Parsed) -> dict[str, str]:
    capture = parsed.capture
    return {
        "riffle.source": capture.source,
        "riffle.feed": capture.feed,
        "riffle.stamp": times.stamp(capture.stamp),
        "riffle.sha256": capture.sha256,
        "riffle.table": parsed.table,
        "riffle.shape": parsed.shape,
        "riffle.paths": json.dumps(parsed.paths, sort_keys=True),
    }


def _kept(capture: Capture, feed: Feed, path: Path) -> Parsed:
    """Read a parsed form's own account of itself.

    Raises:
        Unreadable: The file is not a parsed form of this capture.
    """
    try:
        said = {
            key.decode(): value.decode()
            for key, value in (pq.read_metadata(path).metadata or {}).items()
        }
        if said["riffle.sha256"] != capture.sha256:
            raise KeyError("riffle.sha256")
        return Parsed(
            capture,
            feed.table,
            path,
            said["riffle.shape"],
            json.loads(said["riffle.paths"]),
        )
    except (OSError, ValueError, KeyError) as e:
        raise Unreadable(
            path,
            f"is not the parsed form of {capture.sha256} ({e!r}); delete it and parse "
            "again",
        ) from e


def _written_from(
    database: duckdb.DuckDBPyConnection,
    capture: Capture,
    versions: Sequence[Feed],
    payload: Path,
    parsed: Path,
) -> Parsed:
    """Write an unpacked payload's rows as its capture's parsed form, all or nothing."""
    feed, observed = _fitted(database, capture, versions, payload)
    paths = {_named(path): kind for path, kind in sorted(observed.items())}
    path = parsed / capture.source / feed.parser / f"{capture.sha256}.parquet"
    made = Parsed(
        capture, feed.table, path, hashing.sha256(hashing.canonical(paths)), paths
    )
    said = ", ".join(
        f"{sql.identifier(key)}: {sql.literal(value)}"
        for key, value in _written(made).items()
    )
    column, source = _source(feed, payload)
    with files.replacing(path) as part:
        database.execute(
            f"copy (select {column} from {source}) to {sql.literal(str(part))} "
            f"(format parquet, compression zstd, kv_metadata {{{said}}})"
        )
    return made


def _one(
    database: duckdb.DuckDBPyConnection,
    capture: Capture,
    versions: Sequence[Feed],
    parsed: Path,
    root: Path | None,
) -> Parsed:
    """Return one capture's parsed form, making it when no version of it is kept."""
    for feed in versions:
        path = parsed / capture.source / feed.parser / f"{capture.sha256}.parquet"
        if path.exists():
            return _kept(capture, feed, path)
    body = payloads.rows(
        capture, reading.unpacked(capture, reading.load(capture, root=root))
    )
    with TemporaryDirectory(prefix="riffle-parse-") as scratch:
        payload = Path(scratch) / "payload.json"
        _unpacked(body, payload)
        try:
            return _written_from(database, capture, versions, payload, parsed)
        except duckdb.Error as e:
            raise Unreadable(
                f"{capture.source} {capture.feed} (sha256 {capture.sha256})",
                f"cannot be read as rows ({e})",
            ) from e


def parse(
    captures: Iterable[Capture], feeds: Sequence[Feed], *, root: Path | None = None
) -> list[Parsed]:
    """Return the parsed form of each capture a staging model reads, making any missing.

    A capture of a feed no staging model reads has no parsed form and is left out.

    Args:
        captures: The captures.
        feeds: The feeds the staging models read, the newest shape of each first.
        root: The data directory; the one in use when not given.

    Raises:
        ShapeChanged: A capture fits no version of its feed's shape.
        Unreadable: A capture is damaged, does not unpack, or cannot be read as rows.
    """
    parsed = files.layout(root).parsed
    found = []
    with duckdb.connect() as database:
        for capture in captures:
            versions = [
                feed for feed in feeds if feed.covers(capture.source, capture.feed)
            ]
            if versions:
                found.append(_one(database, capture, versions, parsed, root))
    return found


def notices(parsed: Sequence[Parsed]) -> list[str]:
    """Say how each capture's shape differs from the capture of its feed before it."""
    said = []
    before: dict[tuple[str, str], Parsed] = {}
    for each in sorted(parsed, key=lambda each: (each.capture.stamp, each.capture.at)):
        feed = (each.capture.source, each.capture.feed)
        last = before.get(feed)
        before[feed] = each
        if last is not None and last.shape != each.shape:
            changes = [
                f"gained {path}" for path in each.paths if path not in last.paths
            ]
            changes += [f"lost {path}" for path in last.paths if path not in each.paths]
            changes += [
                f"{path} was {WORDS[last.paths[path]]} and is {WORDS[kind]}"
                for path, kind in each.paths.items()
                if "null" not in (kind, last.paths.get(path, "null"))
                and kind != last.paths[path]
            ]
            if changes:
                said.append(
                    f"{feed[0]} {feed[1]} made {times.stamp(each.capture.stamp)} "
                    f"(sha256 {each.capture.sha256}): {'; '.join(changes)}"
                )
    return said
