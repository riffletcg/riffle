"""Read a build's legality table, and compare it with another system's answers.

The table has one row for each item, format, and market. A status is asked for by the
item's name and the format as a person writes it: the format is put in lower case with
its spaces, hyphens, and underscores taken out, and another name for a format is looked
up in curation. An item or a format the table does not hold is ``unknown``.

``compare`` sets the table beside the answers of the system it replaces, card by card
and format by format. A card one side lacks altogether and a format one side lacks for a
card it holds are counted apart, since an ``unknown`` alone cannot tell them from each
other.
"""

import re
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

import duckdb

import riffle.curation as curation
from riffle.build.driver import CURRENT, where
from riffle.common import files
from riffle.common.errors import Unreadable

UNKNOWN = "unknown"
DATASET = "catalog"
GAME = "mtg"
_SEPARATORS = re.compile(r"[\s_-]+")
# Two items can share a name, a card and a token of it; the one a list is built from is
# meant.
_STATUS = """
    select legalities.status
    from read_parquet(?) as legalities
    inner join read_parquet(?) as items on items.item_id = legalities.item_id
    where legalities.game_id = ? and lower(items.name) = lower(?)
        and legalities.format = ?
        and legalities.retired_at is null
    order by items.collectible desc, items.item_id
    limit 1
"""
_STATUSES = """
    select known.external_id, legalities.format, legalities.status
    from read_parquet(?) as legalities
    inner join read_parquet(?) as known on known.riffle_id = legalities.item_id
    where legalities.game_id = ? and known.source = ? and legalities.retired_at is null
"""

Legality = Mapping[str, Mapping[str, str]]
"""Each card's status in each format it has one in."""


def squeezed(fmt: str) -> str:
    """Return a format's table key: lowered, with no spaces, hyphens, or underscores."""
    return _SEPARATORS.sub("", fmt.strip().lower())


def _format(fmt: str, game: str, curated: Path | None) -> str:
    """Return the format a person means by a name.

    That is the name squeezed, or the format it is another name for.
    """
    key = squeezed(fmt)
    known = (
        code
        for code, each in curation.formats(game, curated).items()
        if key in each.aliases
    )
    return next(known, key)


def status(
    name: str,
    fmt: str,
    build_id: str = CURRENT,
    *,
    game: str = GAME,
    root: Path | None = None,
    curated: Path | None = None,
) -> str:
    """Return an item's format status: legal, not_legal, banned, restricted, or unknown.

    Args:
        name: The item's name, in any case.
        fmt: The format's key, or another name curation knows it by.
        build_id: The build to read; the one the catalog is read from now when not
            given.
        game: The game.
        root: The data directory; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.
    """
    legalities = str(where(build_id, DATASET, "legalities", root=root))
    items = str(where(build_id, DATASET, "items", root=root))
    asked = [legalities, items, game, name.strip(), _format(fmt, game, curated)]
    with duckdb.connect() as held:
        found = held.execute(_STATUS, asked).fetchone()
    return UNKNOWN if found is None else str(found[0])


def statuses(
    build_id: str = CURRENT,
    *,
    game: str = GAME,
    root: Path | None = None,
    curated: Path | None = None,
) -> dict[str, dict[str, str]]:
    """Return each item's status in each format.

    Items are keyed by their id at the game's creating source.
    """
    legalities = str(where(build_id, DATASET, "legalities", root=root))
    known = str(where(build_id, DATASET, "external_ids", root=root))
    scheme = curation.games(curated)[game].seeds["card"]
    found: dict[str, dict[str, str]] = {}
    with duckdb.connect() as held:
        for card, fmt, said in held.execute(
            _STATUSES, [legalities, known, game, scheme]
        ).fetchall():
            found.setdefault(card, {})[fmt] = said
    return found


@dataclass(frozen=True)
class Comparison:
    """What a comparison of a built table with the answers it replaces came to."""

    compared: int
    """The pairs of a card and a format both sides hold."""
    missing_cards: tuple[str, ...]
    """Cards the other system has a status for and the table does not hold."""
    missing_formats: tuple[tuple[str, str], ...]
    """A card the table holds, with a format only the other system has a status for."""
    extra_cards: tuple[str, ...]
    """Cards the table holds and the other system has no status for."""
    extra_formats: tuple[tuple[str, str], ...]
    """A card the other system holds, with a format only the table has a status for."""
    changed: tuple[tuple[str, str, str, str], ...]
    """A card and format whose statuses differ: the other system's, then the table's."""

    @property
    def ok(self) -> bool:
        """Say whether the two agree on every card and format."""
        return not (
            self.missing_cards
            or self.missing_formats
            or self.extra_cards
            or self.extra_formats
            or self.changed
        )


def _lacking(
    has: Legality, other: Legality
) -> tuple[tuple[str, ...], tuple[tuple[str, str], ...]]:
    """Return the cards only one side has a status for.

    For cards both sides have, also return the formats only one side has.
    """
    cards = tuple(
        sorted(card for card, said in has.items() if said and not other.get(card))
    )
    formats = tuple(
        sorted(
            (card, fmt)
            for card, said in has.items()
            if other.get(card)
            for fmt in said
            if fmt not in other[card]
        )
    )
    return cards, formats


def compare(built: Legality, today: Legality) -> Comparison:
    """Compare a built legality table with the other system's for every card and format.

    Args:
        built: The table's statuses, by card and format.
        today: The other system's statuses for the same cards under the same ids,
            leaving out every card and format it does not know.
    """
    missing_cards, missing_formats = _lacking(today, built)
    extra_cards, extra_formats = _lacking(built, today)
    shared = [
        (card, fmt)
        for card, said in built.items()
        for fmt in said
        if fmt in today.get(card, {})
    ]
    changed = tuple(
        sorted(
            (card, fmt, today[card][fmt], built[card][fmt])
            for card, fmt in shared
            if today[card][fmt] != built[card][fmt]
        )
    )
    return Comparison(
        len(shared), missing_cards, missing_formats, extra_cards, extra_formats, changed
    )


@dataclass(frozen=True)
class Answer:
    """One line of an answer key: a card's status in a format, as a person read it."""

    card: str
    format: str
    status: str


def answers(path: Path) -> list[Answer]:
    """Read an answer key: TOML ``[[answers]]``, each with a card, format, and status.

    Raises:
        Unreadable: The file is not such a key.
    """
    try:
        held = files.read_toml(path)
        if held is None:
            raise Unreadable(path, "there is no such file")
        return [
            Answer(str(each["card"]), str(each["format"]), str(each["status"]))
            for each in held["answers"]
        ]
    except (Unreadable, KeyError, TypeError) as e:
        why = e.why if isinstance(e, Unreadable) else repr(e)
        raise Unreadable(path, f"it is not an answer key: {why}") from e
