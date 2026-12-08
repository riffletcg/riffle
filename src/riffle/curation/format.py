"""Official formats, each defined as data, and the legality changes a person records.

A format's file is its definition, key for key as the list evaluator reads it: the
sections a list has and their sizes, the limits on copies and counts, the pool, the
banned and restricted lists, and the named rules it needs. The file names the
definition's own ``schema`` and ``version`` where other curation files have one
``version``.
"""

from collections.abc import Mapping
from dataclasses import asdict, dataclass, field
from datetime import date
from pathlib import Path
from typing import Any

from riffle.common.errors import Unreadable
from riffle.curation.reading import VERSION, Either, Keyed, Table, each, folder, read

# The major version of the format definition these files are written in.
SCHEMA = 1

# The word that says a banned or restricted list is each item's status in the catalog.
LEGALITIES = "legalities"

# What an item is in a format.
STATUSES = ("legal", "not_legal", "banned", "restricted")

_ITEMS = Either(((LEGALITIES,), [str]))
_FORMAT = Table(
    required={
        "schema": (SCHEMA,),
        "game": str,
        "format": str,
        "name": str,
        "version": str,
        "author": str,
        "kind": ("deck", "army", "cube"),
        "sections": [
            Table(
                required={"name": str},
                optional={"min": int, "max": int, "counts": bool},
            )
        ],
    },
    optional={
        "markets": [str],
        "aliases": [str],
        "edition": str,
        "pool": Table(
            required={}, optional={"where": str, "add": [str], "remove": [str]}
        ),
        "limits": [
            Table(
                required={"limit": ("copies", "count", "points")},
                optional={"min": int, "max": int, "where": str, "by": str},
            )
        ],
        "banned": _ITEMS,
        "restricted": _ITEMS,
        "requires": [Table(required={"rule": str}, optional={"params": Keyed(str)})],
        "packs": Table(required={}, open=True),
    },
)
_CHANGE = Table(
    required={
        "format": str,
        "id": str,
        "status": STATUSES,
        "announced": date,
        "url": str,
    },
    optional={"effective": date},
)
_LEGALITY = Table(required={"version": VERSION}, optional={"changes": [_CHANGE]})


@dataclass(frozen=True)
class Section:
    """A named part of a list, its size, and whether its entries count toward limits."""

    name: str
    min: int = 0
    max: int | None = None
    counts: bool = True


@dataclass(frozen=True)
class Limit:
    """A limit on the entries a search expression matches; on all when there is none.

    ``copies`` allows at most ``max`` of one item, or of the items that share the field
    ``by``; ``count`` and ``points`` hold a total between ``min`` and ``max``.
    """

    limit: str
    min: int | None = None
    max: int | None = None
    where: str | None = None
    by: str | None = None


@dataclass(frozen=True)
class Pool:
    """A format's items: those an expression matches, plus and minus named items."""

    where: str | None = None
    add: tuple[str, ...] = ()
    remove: tuple[str, ...] = ()


@dataclass(frozen=True)
class Requirement:
    """A named rule of the game that the format needs, with its parameters."""

    rule: str
    params: Mapping[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class Format:
    """One official format and its rules for a list.

    ``banned`` and ``restricted`` are named items, or ``LEGALITIES`` when each item's
    status comes from the catalog. ``packs`` is a cube's pack recipe, carried as
    written. ``aliases`` are other names people call the format by; they are no part of
    its definition.
    """

    game: str
    format: str
    name: str
    version: str
    author: str
    kind: str
    sections: tuple[Section, ...]
    markets: tuple[str, ...] = ()
    edition: str | None = None
    pool: Pool = Pool()
    limits: tuple[Limit, ...] = ()
    banned: str | tuple[str, ...] = ()
    restricted: str | tuple[str, ...] = ()
    requires: tuple[Requirement, ...] = ()
    packs: Mapping[str, Any] | None = None
    aliases: tuple[str, ...] = ()

    def document(self) -> dict[str, Any]:
        """Return the definition as the document the list evaluator reads."""
        held = asdict(self)
        del held["aliases"]
        # A format with no pool allows every item; an empty pool would allow none.
        if self.pool == Pool():
            del held["pool"]
        return {"schema": SCHEMA, **_written(held)}


def _written(value: Any) -> Any:
    """Return a value as a document holds it.

    Tuples become lists, and a key without a value is dropped.
    """
    if isinstance(value, dict):
        return {key: _written(item) for key, item in value.items() if item is not None}
    if isinstance(value, (list, tuple)):
        return [_written(item) for item in value]
    return value


def _items(value: str | list[str]) -> str | tuple[str, ...]:
    return value if isinstance(value, str) else tuple(value)


def _format(table: Mapping[str, Any]) -> Format:
    pool = table.get("pool", {})
    return Format(
        game=table["game"],
        format=table["format"],
        name=table["name"],
        version=table["version"],
        author=table["author"],
        kind=table["kind"],
        sections=tuple(Section(**section) for section in table["sections"]),
        markets=tuple(table.get("markets", ())),
        edition=table.get("edition"),
        pool=Pool(
            pool.get("where"), tuple(pool.get("add", ())), tuple(pool.get("remove", ()))
        ),
        limits=tuple(Limit(**limit) for limit in table.get("limits", ())),
        banned=_items(table.get("banned", [])),
        restricted=_items(table.get("restricted", [])),
        requires=tuple(
            Requirement(**requirement) for requirement in table.get("requires", ())
        ),
        packs=table.get("packs"),
        aliases=tuple(table.get("aliases", ())),
    )


def formats(game: str, root: Path | None = None) -> dict[str, Format]:
    """Return a game's official formats by format; none when the game has no folder.

    Raises:
        Unreadable: A file is not a format definition, or names another game or format
            than its place says.
    """
    here = folder(root) / "formats" / game
    found = each(here, _FORMAT, name="format")
    for name, table in found.items():
        if table["game"] != game:
            raise Unreadable(
                here / f"{name}.toml",
                f"game is {table['game']!r}, and the folder is {game!r}",
            )
    return {name: _format(table) for name, table in found.items()}


def legality(game: str, root: Path | None = None) -> tuple[dict[str, Any], ...]:
    """Return a game's dated legality changes, recorded by hand; none without a file.

    Each change names a format, an item by its id at the game's creating source, and the
    status the item took, with the date it was announced, the announcement's address,
    and the date it took effect where that is another day.
    """
    table = read(folder(root) / "legality" / f"{game}.toml", _LEGALITY, required=False)
    return tuple(table.get("changes", ()))
