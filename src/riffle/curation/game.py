"""The games Riffle covers, and what a person keeps per game: its tags and its archetype rules."""

from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.curation.reading import VERSION, Keyed, Table, each, folder, read, rest

_GAME = Table(
    required={
        "version": VERSION,
        "code": str,
        "name": str,
        "components": [str],
        "markets": [str],
        "finishes": [str],
        "capabilities": [str],
    },
    optional={
        "creating_source": str,
        "seeds": Keyed(str),
        "recognition": Table(
            required={
                "measured": bool,
                "threshold": float,
                "margin": float,
                "picture_weight": float,
                "code_weight": float,
                "number_weight": float,
                "language_weight": float,
                "code_vetoes": bool,
            },
            optional={"labels": Keyed(str)},
        ),
    },
)
_TAG = Table(
    required={"kind": ("item", "art"), "name": str},
    optional={"parent": str, "description": str},
    open=True,
)
_TAGS = Table(required={"version": VERSION}, optional={"tags": Keyed(_TAG)})
_ARCHETYPES = Table(required={"version": VERSION}, open=True)


@dataclass(frozen=True)
class Game:
    """One game, as its file declares it.

    Attributes:
        code: The short code tables and file names use.
        name: The game's full name.
        components: What the game is made of: cards, units, tokens, and the rest.
        markets: Where a copy exists and is priced.
        finishes: The ways a copy is made that change its value or identity.
        capabilities: What Riffle is declared to do for the game.
        creating_source: The source whose identifiers seed the game's catalog rows, once chosen.
        seeds: The identifier scheme each kind of row is seeded from.
        recognition: The numbers a scan against the game's recognition index is decided by,
            whether they were measured on labelled photographs, and the labels a person reads
            to tell its printings apart, each by the catalog's table and column; none for a
            game that declares no recognition.
    """

    code: str
    name: str
    components: tuple[str, ...]
    markets: tuple[str, ...]
    finishes: tuple[str, ...]
    capabilities: tuple[str, ...]
    creating_source: str | None = None
    seeds: Mapping[str, str] = field(default_factory=dict)
    recognition: Mapping[str, Any] = field(default_factory=dict)


def games(root: Path | None = None) -> dict[str, Game]:
    """Return every game by its code."""
    found = each(folder(root) / "games", _GAME, name="code")
    return {
        code: Game(
            code=code,
            name=table["name"],
            components=tuple(table["components"]),
            markets=tuple(table["markets"]),
            finishes=tuple(table["finishes"]),
            capabilities=tuple(table["capabilities"]),
            creating_source=table.get("creating_source"),
            seeds=table.get("seeds", {}),
            recognition=table.get("recognition", {}),
        )
        for code, table in found.items()
    }


def tags(game: str, root: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return Riffle's own tags for a game, by tag; none when the game has no file."""
    table = read(folder(root) / "tags" / f"{game}.toml", _TAGS, required=False)
    return table.get("tags", {})


def archetypes(game: str, root: Path | None = None) -> dict[str, Any]:
    """Return a game's archetype rules as its file gives them; none when the game has no file."""
    return rest(read(folder(root) / "archetypes" / f"{game}.toml", _ARCHETYPES, required=False))
