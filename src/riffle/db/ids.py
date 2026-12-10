"""Riffle's own IDs for cards, printings, and sets, derived from their creator's IDs.

Each gets a UUIDv5: a hash of a fixed namespace and a seed, "<source>:<id>"
(scryfall_oracle:<oracle id> for a Magic card, scryfall:<id> for a printing,
scryfall_set:<id> for a set). The same seed gives the same UUID on every
machine, forever, so loading the sources into an empty database reproduces
every ID. The source only seeds an ID; the ID is ours, and outlives the source.

Exactly one source per game creates catalog rows (CREATORS); every other source
maps its IDs onto rows that exist, through external_ids.

aliases.toml, beside this file, covers the rare upstream rename (Scryfall
occasionally gives a card a new oracle id): it maps the new ID to the one the
row was first derived from, so the row keeps its UUID. Derivation always
applies it, so the database stays equal to a rebuild from the sources: an alias
added after the renamed ID was first loaded moves that ID's rows back on the
next load, and the row derived from the new ID is retired.

Only the catalog loader derives IDs. Everything else looks them up in
external_ids, which also holds the IDs other sources use.
"""

import errno
import os
import uuid
from collections.abc import Mapping
from dataclasses import astuple, dataclass
from pathlib import Path

from riffle.common.files import read_toml

# uuid5(NAMESPACE_URL, "https://github.com/keltzbm/riffle"), fixed forever: changing it
# changes every ID.
NAMESPACE = uuid.UUID("342dbddf-684c-583b-ac93-fd7c00cca17c")

ALIASES_FILE = Path(__file__).with_name("aliases.toml")

# Source -> {renamed ID: the ID the row was first derived from}.
Aliases = Mapping[str, Mapping[str, str]]


@dataclass(frozen=True)
class Creators:
    """The sources whose IDs seed one game's cards, printings, and sets."""

    card: str
    printing: str
    set: str


CREATORS: dict[str, Creators] = {
    "mtg": Creators(card="scryfall_oracle", printing="scryfall", set="scryfall_set"),
}


def creating_sources() -> set[str]:
    """Return every source that creates catalog rows, for any game."""
    return {source for creators in CREATORS.values() for source in astuple(creators)}


def seed(source: str, external_id: str, aliases: Aliases | None = None) -> str:
    """Return what an ID is derived from: "<source>:<id>", after any alias."""
    first = (aliases or {}).get(source, {}).get(external_id, external_id)
    return f"{source}:{first}"


def derive(source: str, external_id: str, aliases: Aliases | None = None) -> uuid.UUID:
    """Return Riffle's ID for a source's ID: the UUIDv5 of its seed."""
    return uuid.uuid5(NAMESPACE, seed(source, external_id, aliases))


def load_aliases(path: Path = ALIASES_FILE) -> dict[str, dict[str, str]]:
    """Read the alias tables, checked.

    Each table must be a known creating source's, map string IDs to string IDs, and have
    no chains: an alias points at the ID the row was first derived from, never at
    another alias.

    Raises:
        FileNotFoundError: There is no file. Aliases change derived IDs, so a missing
            file is never read as no aliases.
        ValueError: A table breaks one of the rules above.
    """
    raw = read_toml(path)
    if raw is None:
        raise FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), str(path))
    known = creating_sources()
    for source, table in raw.items():
        if source not in known:
            raise ValueError(
                f"{path.name}: [{source}] isn't a creating source "
                f"({', '.join(sorted(known))})"
            )
        if not isinstance(table, dict) or not all(
            isinstance(v, str) for v in table.values()
        ):
            raise ValueError(
                f"{path.name}: [{source}] must map IDs to IDs, both quoted"
            )
        chained = sorted(new for new, first in table.items() if first in table)
        if chained:
            raise ValueError(
                f"{path.name}: [{source}] {', '.join(chained)} point at other aliases; "
                "point them at the first ID instead"
            )
    return raw
