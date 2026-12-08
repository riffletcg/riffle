"""Put what the models read into the build's database.

That is the captures, the curation, and the last build.

The models read three things, each a schema of the database. A source's schema has one
relation per feed and shape version: every row of every chosen capture, with the capture
it came from. ``curation`` has what a person keeps about the data, a table per kind of
file. ``build`` has the build's own facts: its inputs, when it was started, and what the
build before it held, which the quality gates compare against.

Every time is UTC and is kept without a zone, so no query depends on the zone of the
machine.
"""

from collections.abc import Iterable, Mapping, Sequence
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import duckdb
import pyarrow as pa

import riffle.curation as curation
from riffle.build import identity, sql
from riffle.build.parsing import Parsed
from riffle.build.project import THREADS, Feed

TEXT = pa.string()
TEXTS = pa.list_(TEXT)
TIME = pa.timestamp("us")
CAPTURE = {
    "capture_feed": "varchar",
    "capture_stamp": "timestamp",
    "capture_at": "timestamp",
    "capture_sha256": "varchar",
}
"""The columns every row of a feed carries about the capture it came from."""


def connect(database: Path) -> duckdb.DuckDBPyConnection:
    """Open a build's database with the settings every query of a build runs under."""
    held = duckdb.connect(str(database))
    held.execute(f"set threads = {THREADS}")
    held.execute("set TimeZone = 'UTC'")
    return held


def plain(at: datetime) -> datetime:
    """Return a time in UTC without its zone, as the database keeps it."""
    return at.astimezone(UTC).replace(tzinfo=None)


def _table(
    database: duckdb.DuckDBPyConnection,
    name: str,
    columns: Mapping[str, pa.DataType],
    rows: Iterable[Any],
) -> None:
    """Make one table from rows, each a tuple in the order of the columns."""
    schema = pa.schema(list(columns.items()))
    held = pa.Table.from_pylist(
        [dict(zip(columns, row, strict=True)) for row in rows], schema=schema
    )
    database.register("loading", held)
    database.execute(f"create or replace table {name} as select * from loading")
    database.unregister("loading")


def inputs(
    database: duckdb.DuckDBPyConnection, feeds: Sequence[Feed], parsed: Sequence[Parsed]
) -> None:
    """Give the staging models their rows: one relation per feed and shape version.

    A feed no capture was chosen for is an empty table with the feed's columns, so every
    model builds whatever the store holds.
    """
    database.execute("create schema if not exists build")
    _table(
        database,
        "build.inputs",
        {
            "source": TEXT,
            "feed": TEXT,
            "stamp": TIME,
            "at": TIME,
            "sha256": TEXT,
            "relation": TEXT,
            "path": TEXT,
            "shape": TEXT,
        },
        (
            (
                each.capture.source,
                each.capture.feed,
                plain(each.capture.stamp),
                plain(each.capture.at),
                each.capture.sha256,
                each.table,
                str(each.path),
                each.shape,
            )
            for each in parsed
        ),
    )
    for feed in feeds:
        paths = [
            str(each.path)
            for each in parsed
            if (each.capture.source, each.table) == (feed.source, feed.table)
        ]
        database.execute(f'create schema if not exists "{feed.source}"')
        relation = f'"{feed.source}"."{feed.table}"'
        if paths:
            database.execute(
                f"create or replace view {relation} as select rows.* exclude "
                "(filename), read.feed as capture_feed, read.stamp as capture_stamp, "
                "read.at as capture_at, read.sha256 as capture_sha256 from "
                f"read_parquet([{', '.join(map(sql.literal, paths))}], filename = "
                "true) as rows join build.inputs as read on read.path = rows.filename"
            )
        else:
            columns = [
                f'cast(null as {column.type}) as "{column.name}"'
                for column in feed.columns
            ]
            columns += [
                f"cast(null as {kind}) as {name}" for name, kind in CAPTURE.items()
            ]
            database.execute(
                f"create or replace table {relation} as select {', '.join(columns)} "
                "where false"
            )


def _formats(root: Path | None, games: Iterable[str]) -> tuple[list[Any], list[Any]]:
    formats, aliases = [], []
    for game in games:
        for code, each in curation.formats(game, root).items():
            own = curation.LEGALITIES in (each.banned, each.restricted)
            formats.append(
                (
                    game,
                    code,
                    each.name,
                    each.kind,
                    list(each.markets),
                    each.version,
                    own,
                )
            )
            aliases += [(game, alias, code) for alias in each.aliases]
    return formats, aliases


def _archetypes(root: Path | None, games: Iterable[str]) -> list[Any]:
    """Return each game's archetypes in the order its file lists them.

    Each comes with the method that labels by them.
    """
    found = []
    for game in games:
        rules = curation.archetypes(game, root)
        for position, each in enumerate(rules.get("archetypes", ()), start=1):
            found.append(
                (
                    game,
                    each["format"],
                    each["name"],
                    position,
                    list(each["cards"]),
                    rules["method"],
                    str(rules["method_version"]),
                )
            )
    return found


def curated(database: duckdb.DuckDBPyConnection, root: Path | None = None) -> None:
    """Load what a person keeps about the data, a table per kind of file.

    Args:
        database: The build's database.
        root: The curation folder; the checkout's own when not given.
    """
    games = curation.games(root)
    schemes = sorted(
        {scheme for game in games.values() for scheme in game.seeds.values()}
    )
    formats, format_aliases = _formats(root, games)
    quality = curation.quality(root)
    database.execute("create schema if not exists curation")
    _table(
        database,
        "curation.games",
        {
            "game_id": TEXT,
            "name": TEXT,
            "components": TEXTS,
            "markets": TEXTS,
            "finishes": TEXTS,
            "creating_source": TEXT,
        },
        (
            (
                code,
                game.name,
                list(game.components),
                list(game.markets),
                list(game.finishes),
                game.creating_source,
            )
            for code, game in games.items()
        ),
    )
    _table(
        database,
        "curation.seeds",
        {"game_id": TEXT, "kind": TEXT, "scheme": TEXT},
        (
            (code, kind, scheme)
            for code, game in games.items()
            for kind, scheme in game.seeds.items()
        ),
    )
    _table(
        database,
        "curation.formats",
        {
            "game_id": TEXT,
            "format": TEXT,
            "name": TEXT,
            "kind": TEXT,
            "markets": TEXTS,
            "definition_version": TEXT,
            "from_catalog": pa.bool_(),
        },
        formats,
    )
    _table(
        database,
        "curation.format_aliases",
        {"game_id": TEXT, "alias": TEXT, "format": TEXT},
        format_aliases,
    )
    _table(
        database,
        "curation.aliases",
        {"scheme": TEXT, "renamed_id": TEXT, "first_id": TEXT},
        (
            (scheme, renamed, first)
            for scheme in schemes
            for renamed, first in curation.aliases(scheme, root).items()
        ),
    )
    _table(
        database,
        "curation.merges",
        {"scheme": TEXT, "retired_id": TEXT, "survivor_id": TEXT},
        (
            (scheme, retired, survivor)
            for scheme in schemes
            for retired, survivor in curation.merges(scheme, root).items()
        ),
    )
    _table(
        database,
        "curation.languages",
        {"source": TEXT, "code": TEXT, "lang": TEXT},
        (
            (source, code, lang)
            for source, table in curation.sources(root).items()
            for code, lang in table.get("languages", {}).items()
        ),
    )
    _table(
        database,
        "curation.tags",
        {
            "game_id": TEXT,
            "tag": TEXT,
            "kind": TEXT,
            "name": TEXT,
            "parent_tag": TEXT,
            "description": TEXT,
        },
        (
            (
                code,
                tag,
                each["kind"],
                each["name"],
                each.get("parent"),
                each.get("description"),
            )
            for code in games
            for tag, each in curation.tags(code, root).items()
        ),
    )
    _table(
        database,
        "curation.legality_changes",
        {
            "game_id": TEXT,
            "format": TEXT,
            "id": TEXT,
            "status": TEXT,
            "announced": pa.date32(),
            "effective": pa.date32(),
            "url": TEXT,
        },
        (
            (
                code,
                each["format"],
                each["id"],
                each["status"],
                each["announced"],
                each.get("effective", each["announced"]),
                each["url"],
            )
            for code in games
            for each in curation.legality(code, root)
        ),
    )
    _table(
        database,
        "curation.external_ids",
        {"source": TEXT, "external_id": TEXT, "seed": TEXT},
        (
            (each["source"], str(each["external_id"]), each["seed"])
            for each in curation.corrections("external_ids", root)
        ),
    )
    sources = curation.sources(root)
    _table(
        database,
        "curation.sources",
        {
            "source": TEXT,
            "internal_only": pa.bool_(),
            "show_handle": pa.bool_(),
            "win_rates": pa.bool_(),
            "profile_url": TEXT,
            "title": TEXT,
            "games": TEXTS,
            "attribution": TEXT,
            "zone": TEXT,
        },
        (
            (
                source,
                table.get("internal_only", False),
                table.get("show_handle", False),
                table.get("win_rates", True),
                table.get("profile_url", ""),
                table.get("title"),
                table.get("games"),
                table.get("attribution", ""),
                table.get("options", {}).get("zone", "UTC"),
            )
            for source, table in sources.items()
        ),
    )
    _table(
        database,
        "curation.rules_documents",
        {"source": TEXT, "feed": TEXT, "game_id": TEXT, "kind": TEXT, "title": TEXT},
        (
            (source, each["feed"], each["game"], each["kind"], each["title"])
            for source, table in sources.items()
            for each in table.get("options", {}).get("documents", ())
        ),
    )
    _table(
        database,
        "curation.currencies",
        {"currency": TEXT, "name": TEXT, "kind": TEXT, "game_id": TEXT},
        (
            (each.code, each.name, each.kind, each.game)
            for each in curation.currencies(root).values()
        ),
    )
    _table(
        database,
        "curation.vendors",
        {
            "vendor": TEXT,
            "name": TEXT,
            "market": TEXT,
            "currency": TEXT,
            "sources": TEXTS,
            "attribution": TEXT,
            "affiliate": pa.bool_(),
        },
        (
            (
                each.code,
                each.name,
                each.market,
                each.currency,
                list(each.sources),
                each.attribution,
                each.affiliate,
            )
            for each in curation.vendors(root).values()
        ),
    )
    conditions = curation.conditions(root)
    _table(
        database,
        "curation.conditions",
        {
            "scale": TEXT,
            "grade": TEXT,
            "rank": pa.int16(),
            "label": TEXT,
            "description": TEXT,
        },
        (
            (each.scale, each.grade, each.rank, each.label, each.description)
            for each in conditions.grades
        ),
    )
    _table(
        database,
        "curation.condition_mappings",
        {
            "from_scale": TEXT,
            "from_grade": TEXT,
            "to_scale": TEXT,
            "to_grade": TEXT,
            "kind": TEXT,
        },
        (
            (each.from_scale, each.from_grade, each.to_scale, each.to_grade, each.kind)
            for each in conditions.mappings
        ),
    )
    _table(
        database,
        "curation.archetypes",
        {
            "game_id": TEXT,
            "format": TEXT,
            "archetype": TEXT,
            "position": pa.int32(),
            "cards": TEXTS,
            "method": TEXT,
            "method_version": TEXT,
        },
        _archetypes(root, games),
    )
    _table(
        database,
        "curation.known_items",
        {"game_id": TEXT, "name": TEXT, "set_code": TEXT, "collector_number": TEXT},
        ((each.game, each.name, each.set, each.number) for each in quality.known),
    )


def run(
    database: duckdb.DuckDBPyConnection,
    created: datetime,
    rows: Mapping[tuple[str, str], int],
    matching: Sequence[Mapping[str, Any]],
    all_time: Mapping[tuple[str, str], int] | None = None,
) -> None:
    """Load the build's own facts: when it started, and what the build before it held.

    Args:
        database: The build's database.
        created: When the build started.
        rows: The rows of each table of the build each dataset is read from now, by
            dataset and table; none for a first build.
        matching: That build's count of matched ids for each source.
        all_time: Of those, the rows over every event of each table counted over spans
            of days.
    """
    spans = all_time or {}
    database.execute("create schema if not exists build")
    _table(database, "build.run", {"created": TIME}, [(plain(created),)])
    _table(
        database,
        "build.previous",
        {
            "dataset": TEXT,
            "relation": TEXT,
            "rows": pa.int64(),
            "all_time_rows": pa.int64(),
        },
        (
            (dataset, table, count, spans.get((dataset, table)))
            for (dataset, table), count in rows.items()
        ),
    )
    _table(
        database,
        "build.previous_matching",
        {"source": TEXT, "ids": pa.int64(), "matched": pa.int64()},
        ((each["source"], each["ids"], each["matched"]) for each in matching),
    )


def served(database: duckdb.DuckDBPyConnection, folders: Mapping[str, Path]) -> None:
    """Give the models the tables a build serves now.

    Each dataset is a schema, ``served_<dataset>``.

    Args:
        database: The build's database.
        folders: The folder of each dataset served, by dataset.
    """
    for dataset, folder in sorted(folders.items()):
        database.execute(f'create schema if not exists "served_{dataset}"')
        for path in sorted(folder.glob("*.parquet")):
            database.execute(
                f'create or replace view "served_{dataset}"."{path.stem}" as '
                f"select * from read_parquet({sql.literal(str(path))})"
            )


def prepared(database: Path) -> duckdb.DuckDBPyConnection:
    """Open a new build's database and give it the id function."""
    held = connect(database)
    identity.register(held)
    return held
