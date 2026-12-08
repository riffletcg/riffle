"""The rights gate row by row, for a dataset whose tables mix sources.

A table whose schema names a ``sourced_by`` column names, in that column, the source
each row is read from. Such a table is gated a row at a time: a row of a source that may
be released goes to the public channel, a row of a source that may only be shown goes to
the private channel, and a row of a source kept internal, or whose terms allow neither,
goes nowhere.

Other tables follow those rows. A table follows another when it has a column named as
the other's key, a key of one column: lists follow events by ``event_id``, a list's
entries follow the lists by ``list_id``, and so on down. The tables are followed outward
from the ones that name a source, nearest first, so a table follows only tables nearer
the sources than itself. A row goes where every row it follows goes, and nowhere when
one of them goes nowhere or is not there.

A table that follows rows is fed, beside the sources of its rows, by sources of its own,
such as the catalog a list's names are resolved against. Those are gated as a whole
table is: one kept internal leaves the table out, one whose terms allow neither refuses
it, and one that may only be shown sends all its rows to the private channel.
"""

import json
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field

import pyarrow as pa

from riffle.releases.rights import INTERNAL, RELEASE, SHOW

SOURCED_BY = b"sourced_by"
ORIGIN = b"origin"
CHANNELS = (RELEASE, SHOW)
"""Where a row may go, the freest first."""


def _sourced_by(schema: pa.Schema) -> str:
    return str((schema.metadata or {}).get(SOURCED_BY, b"").decode())


def _key(schema: pa.Schema) -> list[str]:
    key: list[str] = json.loads((schema.metadata or {}).get(b"key", b"[]"))
    return key


def follows(schemas: Mapping[str, pa.Schema]) -> dict[str, tuple[str, ...]]:
    """Return each table gated row by row, with the tables its rows follow.

    A table that names its sources follows none.

    Args:
        schemas: Every table of a dataset, by name, with its key in the metadata.
    """
    found: dict[str, tuple[str, ...]] = {
        name: () for name, held in schemas.items() if _sourced_by(held)
    }
    nearest = list(found)
    while nearest:
        keys = {
            _key(schemas[name])[0]: name
            for name in nearest
            if len(_key(schemas[name])) == 1
        }
        nearest = []
        for name, held in sorted(schemas.items()):
            if name not in found:
                parents = tuple(
                    sorted(keys[column] for column in held.names if column in keys)
                )
                if parents:
                    found[name] = parents
                    nearest.append(name)
    return found


@dataclass(frozen=True)
class Gated:
    """Where the rows of the tables gated row by row go."""

    channels: Mapping[str, Mapping[str, tuple[pa.Table, frozenset[str]]]] = field(
        default_factory=dict
    )
    """For each channel, each table's rows that go there.

    Each comes with the sources the release names for the table."""
    left_out: tuple[str, ...] = ()
    """Tables that go to no channel because a source kept internal feeds them."""
    refused: Mapping[str, tuple[str, ...]] = field(default_factory=dict)
    """Tables some of whose sources' terms allow neither, with those sources."""


def gate(
    tables: Mapping[str, pa.Table],
    followed: Mapping[str, tuple[str, ...]],
    fed: Mapping[str, frozenset[str]],
    allowed: Callable[[str], str | None],
) -> Gated:
    """Gate each table that ``follows`` names, a row at a time.

    Args:
        tables: Each table's rows, by name.
        followed: What ``follows`` returned for the dataset.
        fed: The sources that feed each table, by its lineage.
        allowed: What a source may do in the dataset: release, show, internal, or none.
    """
    keyed: dict[str, dict[object, str | None]] = {}
    sourced: dict[str, frozenset[str]] = {}
    channels: dict[str, dict[str, tuple[pa.Table, frozenset[str]]]] = {
        channel: {} for channel in CHANNELS
    }
    left_out, refused = [], {}
    # A table's rows are placed after the rows it follows: ``follows`` lists the nearest
    # first.
    for name, parents in followed.items():
        rows = tables[name]
        if parents:
            sourced[name] = frozenset().union(*(sourced[parent] for parent in parents))
            looked = [
                [
                    keyed[parent].get(value)
                    for value in rows.column(_column(tables[parent])).to_pylist()
                ]
                for parent in parents
            ]
            places = [_least(found) for found in zip(*looked, strict=True)]
        else:
            named = rows.column(_sourced_by(rows.schema)).to_pylist()
            sourced[name] = fed[name] | frozenset(named)
            places = [
                allowed(source) if allowed(source) in CHANNELS else None
                for source in named
            ]
        own = fed[name] - sourced[name]
        whole = {allowed(source) for source in own}
        blocked = tuple(
            sorted(source for source in sourced[name] | own if allowed(source) is None)
        )
        if blocked:
            refused[name] = blocked
        if INTERNAL in whole or None in whole:
            places = [None] * rows.num_rows
        elif SHOW in whole:
            places = [None if place is None else SHOW for place in places]
        if len(_key(rows.schema)) == 1:
            keyed[name] = dict(
                zip(rows.column(_column(rows)).to_pylist(), places, strict=True)
            )
        for channel in CHANNELS:
            carried = frozenset(
                source
                for source in sourced[name]
                if _goes(allowed(source), channel, whole)
            )
            if carried:
                kept = rows.filter(
                    pa.array([place == channel for place in places], pa.bool_())
                )
                channels[channel][name] = (
                    _origins(kept, sourced[name], carried),
                    carried | own,
                )
        internal = any(allowed(source) == INTERNAL for source in sourced[name] | own)
        if internal and not any(name in held for held in channels.values()):
            left_out.append(name)
    return Gated(channels, tuple(sorted(left_out)), refused)


def _column(rows: pa.Table) -> str:
    return _key(rows.schema)[0]


def _least(found: tuple[str | None, ...]) -> str | None:
    """Return where a row goes that follows rows going to each of these places."""
    if None in found:
        return None
    return SHOW if SHOW in found else RELEASE


def _goes(allowed: str | None, channel: str, whole: set[str | None]) -> bool:
    """Say whether a source's rows go to a channel.

    The table's own sources have their say first.
    """
    if allowed not in CHANNELS or INTERNAL in whole or None in whole:
        return False
    return channel == (SHOW if SHOW in whole else allowed)


def _origins(
    rows: pa.Table, sourced: frozenset[str], named: frozenset[str]
) -> pa.Table:
    """Name only the sources the release keeps as each column's origin.

    This is for each column read from the rows' sources.
    """
    fields = []
    for column in rows.schema:
        held = (column.metadata or {}).get(ORIGIN, b"").decode()
        parts = set(held.split(",")) if held else set()
        renamed = bool(parts) and parts <= sourced and not parts <= named
        fields.append(
            column.with_metadata(
                {**column.metadata, ORIGIN: ",".join(sorted(named)).encode()}
            )
            if renamed
            else column
        )
    return rows.cast(pa.schema(fields, metadata=rows.schema.metadata))
