"""What a build says of a game's items, in the form the core reads a list against.

A list is resolved against the names and printings of the search dataset, joined by the
core as every device joins them, and checked against one row an item. Only an item the
core names collectible, one a list can be built from, is matched by a list's line: a
token, an emblem, or an art card is not. Each item's card is kept beside: its search
fields, and what the catalog holds of it beyond them, such as a Magic card's layout and
the mana a land makes.
"""

import json
from collections.abc import Mapping
from dataclasses import dataclass, field
from functools import cache, cached_property
from pathlib import Path
from typing import Any

import riffle_core

import riffle.build as build
from riffle.build import search

CATALOG = "catalog"
KEPT_APART = frozenset(
    {"item_id", "game_id", "first_seen", "last_seen", "retired_at", "updated_at"}
)
"""The columns of a catalog row that say what the row is, not what the card is."""


@dataclass(frozen=True)
class Card:
    """An item as a list's lines read it.

    Attributes:
        item_id: The item.
        name: Its own name, as the catalog gives it.
        fields: Its search fields, as the core's search and format checks read them.
        extra: What else the catalog holds of it, by column: the game's own card table
            and the card's extra details, such as a Magic card's ``layout`` and
            ``produced_mana``.
    """

    item_id: str
    name: str
    fields: Mapping[str, Any] = field(default_factory=dict)
    extra: Mapping[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class Release:
    """A game's items, names, and printings in one build."""

    game: str
    build_id: str
    """The build of the search dataset read.

    It names the release a result is stamped with."""
    names: tuple[riffle_core.NameRow, ...]
    products: tuple[riffle_core.ProductRow, ...]
    cards: Mapping[str, Card]

    @cached_property
    def index(self) -> riffle_core.SearchIndex:
        """Return names and printings made ready once for matching any number of lists.

        The index is asked only to match lists, so it is given no rows to search.
        """
        return riffle_core.SearchIndex(
            self.game, self.build_id, [], list(self.names), list(self.products)
        )

    def rows(self) -> list[riffle_core.Row]:
        """Return one row an item, as a format check reads it."""
        return [
            riffle_core.Row(card.item_id, dict(card.fields))
            for card in self.cards.values()
        ]

    def name(self, item_id: str | None, fallback: str = "") -> str:
        """Return an item's name, or the fallback for one the release does not know."""
        card = self.cards.get(item_id or "")
        return card.name if card is not None else fallback


def _extra(build_id: str, game: str, root: Path | None) -> dict[str, dict[str, Any]]:
    """Return what the catalog holds of each card beyond its search fields."""
    found: dict[str, dict[str, Any]] = {}
    held = build.manifest(build_id, root=root)
    tables = {each["table"] for each in held["tables"] if each["dataset"] == CATALOG}
    for table in ("cards", f"{game}_cards"):
        if table in tables:
            for row in build.rows(build_id, CATALOG, table, root=root):
                if row["game_id"] == game:
                    more = json.loads(row.pop("extra", None) or "{}")
                    kept = {
                        key: value
                        for key, value in row.items()
                        if key not in KEPT_APART
                    }
                    found.setdefault(row["item_id"], {}).update(kept | more)
    return found


@cache
def _release(build_id: str, catalog: str, game: str, root: Path | None) -> Release:
    joined = search.dataset(build_id, game, root=root)
    items = {each.product_id: each.item_id for each in joined.products}
    collectible = set(joined.collectible)
    own = {
        row["item_id"]: row["name"]
        for row in build.rows(catalog, CATALOG, "items", root=root)
        if row["game_id"] == game
    }
    extra = _extra(catalog, game, root)
    cards: dict[str, Card] = {}
    for row in joined.rows:
        item_id = items[row.id]
        if item_id not in cards:
            fields = dict(row.fields)
            called = fields.get("name")
            name = own.get(item_id) or (
                called[0] if isinstance(called, list) and called else item_id
            )
            cards[item_id] = Card(item_id, name, fields, extra.get(item_id, {}))
    return Release(
        game,
        build_id,
        tuple(each for each in joined.names if each.item_id in collectible),
        tuple(each for each in joined.products if each.item_id in collectible),
        cards,
    )


def release(
    game: str, build_id: str = build.CURRENT, *, root: Path | None = None
) -> Release:
    """Return a game's release in a build, read once a process.

    Args:
        game: The game.
        build_id: The build; the one the search and catalog datasets are read from now
            when not given.
        root: The data directory; the one in use when not given.
    """
    which = (
        build.current(search.DATASET, root=root)
        if build_id == build.CURRENT
        else build_id
    ) or build_id
    catalog = (
        build.current(CATALOG, root=root) if build_id == build.CURRENT else build_id
    ) or build_id
    return _release(which, catalog, game, root)
