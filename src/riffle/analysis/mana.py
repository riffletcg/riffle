"""A Magic card as mana analyses read it: if it is a land, what it makes, and its cost.

A card with faces is read by its front face: its cost and its type are the first face's,
the face it is cast or played by on curve. A cost is read pip by pip into a number of
generic mana and named kinds, the form the core's ``Cost`` takes: a coloured pip or
``{C}`` is a kind of its own, and a hybrid pip such as ``{W/U}`` is a kind that every
land making either colour can pay, which keeps the core's matching of pips to lands
exact. A Phyrexian pip is generic, since life can pay it; X is nothing. A pip the core
cannot hold, such as ``{2/W}`` or snow, leaves the card out, and the analyses count it.

What a land makes is what the catalog says, but for kinds of land whose mana depends on
the list or the game. A land that makes nothing itself and searches for lands, such as
Polluted Delta or Evolving Wilds, makes what the lands of the list it can find make, as
Karsten counts a fetch. A land that makes its commander's colour identity, such as
Command Tower, makes that identity in a Commander list and nothing in another; so does a
land that makes what an opponent's lands could, such as Exotic Orchard, which Karsten
counts as three-fourths of a source of any colour in a pod of four. A land that makes
what another land of yours could, such as Reflecting Pool, makes no colour of its own:
it copies a colour another land in play makes, so it helps only a spell of more than one
coloured pip.
"""

import re
from collections import Counter
from collections.abc import Sequence
from dataclasses import dataclass

from riffle.analysis.report import Source
from riffle.build import registry
from riffle.common.colours import WUBRG, in_order
from riffle.lists import Card, Kept

BASIC_NAMES = frozenset({"Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"})
SNOW = "Snow-Covered "
RESOURCES = "resources"
"""The capability a game declares when its cards are paid for with resources."""
COLOURLESS = "C"
KINDS_HELD = 6
"""The most kinds a cost of the core may name."""
HAND = 7
COMMANDER = "commander"
_PIP = re.compile(r"\{([^}]*)\}")
_FACES = " // "
_ORDER = (*WUBRG, COLOURLESS)
LAND_TYPES = frozenset({"Plains", "Island", "Swamp", "Mountain", "Forest"})
_SEARCH = re.compile(
    r"search your library for (?:an?|one|up to \w+) (?P<basic>basic )?(?P<what>.+?) "
    r"cards?\b",
    re.IGNORECASE,
)
_IDENTITY = re.compile(r"commander.s colou?r identity", re.IGNORECASE)
_OPPONENTS = re.compile(
    r"that a land an opponent controls could produce", re.IGNORECASE
)
_YOURS = re.compile(r"that an? \w+ you control could produce", re.IGNORECASE)
KARSTEN_SOURCE = Source(
    "Frank Karsten, How Many Sources Do You Need to Consistently Cast Your Spells? A "
    "2022 Update, TCGplayer, 2 August 2022, updated 13 February 2025",
    "https://www.tcgplayer.com/content/article/How-Many-Sources-Do-You-Need-to-"
    "Consistently-Cast-Your-Spells-A-2022-Update/dc23a7d2-0a16-4c0b-ad36-586fcca03ad8/",
)
"""Karsten's tables of coloured sources, and the London mulligan rule they assume."""


@dataclass(frozen=True)
class Requirement:
    """The core's cost: generic mana and each named kind's count, in WUBRG order."""

    generic: int
    kinds: tuple[tuple[str, int], ...]

    @property
    def value(self) -> int:
        """Return its mana value: every pip counted once, X as nothing."""
        return self.generic + sum(count for _kind, count in self.kinds)


@dataclass(frozen=True)
class Search:
    """What a land's search of its library finds: basics or any land, of which types.

    Attributes:
        basic: Whether it finds basic lands only.
        types: The land types it finds; empty when it finds a land of any type.
    """

    basic: bool
    types: frozenset[str]


@dataclass(frozen=True)
class Entry:
    """One card of a list's main deck, its copies summed over the lines that hold it."""

    name: str
    copies: int
    card: Card | None


def games() -> set[str]:
    """Return the games whose curation file declares that their cards cost resources."""
    return {
        code
        for code, game in registry.read().games.items()
        if RESOURCES in game.capabilities
    }


def entries(kept: Kept) -> list[Entry]:
    """Return a list's main deck, one entry a card, in order of first mention."""
    copies: Counter[str] = Counter()
    first: dict[str, Entry] = {}
    for line in kept.lines:
        if line.top == "main":
            key = line.item_id or f"unmatched:{line.name}"
            copies[key] += line.count
            first.setdefault(key, Entry(line.name, 0, line.card))
    return [Entry(each.name, copies[key], each.card) for key, each in first.items()]


def commander(kept: Kept) -> bool:
    """Say whether a list is played as Commander: of that format, or with a commander.

    Its first mulligan is free and its first turn draws, as in any game of more than
    two players.
    """
    return kept.format == COMMANDER or any(line.top == COMMANDER for line in kept.lines)


def front(text: str | None) -> str:
    """Return the first face of a card's text, such as its cost or its type line."""
    return (text or "").split(_FACES)[0]


def types(card: Card) -> str:
    """Return a card's front face's types, before the dash that leads its subtypes."""
    return front(card.fields.get("type") or card.extra.get("type_line")).split("—")[0]


def subtypes(card: Card) -> frozenset[str]:
    """Return a card's front face's subtypes, after the dash, such as ``Island``."""
    line = front(card.fields.get("type") or card.extra.get("type_line"))
    return frozenset(line.split("—")[1].split()) if "—" in line else frozenset()


def is_land(card: Card) -> bool:
    """Say whether a card's front face is a land."""
    return "Land" in types(card).split()


def is_basic(card: Card | None, name: str = "") -> bool:
    """Say whether a card is a basic land, which a list may hold any number of.

    Args:
        card: The card, read by its type line.
        name: Its name, read only when the release has no such card.
    """
    if card is not None:
        return "Basic" in types(card).split() and is_land(card)
    return name.removeprefix(SNOW) in BASIC_NAMES


def plain_basic(card: Card | None, name: str = "") -> bool:
    """Say whether a card is a basic land, not snow-covered, which everyone owns."""
    kind = types(card) if card is not None else name
    return is_basic(card, name) and "Snow" not in kind


def makes(card: Card) -> frozenset[str]:
    """Return the mana a card makes, as the catalog gives it: colours and ``C``."""
    return frozenset(card.extra.get("produced_mana") or ())


def search(card: Card) -> Search | None:
    """Read what a land searches its library for from its rules text.

    Returns:
        What it finds; None for a card that is no land or finds no land.
    """
    found = _SEARCH.search(card.fields.get("text") or "") if is_land(card) else None
    if found is not None:
        words = frozenset(re.findall(r"\w+", found["what"]))
        named = words & LAND_TYPES
        if named or "land" in words:
            return Search(found["basic"] is not None, named)
    return None


def finds(searched: Search, card: Card) -> bool:
    """Say whether a land's search can find a card."""
    return (
        is_land(card)
        and (not searched.basic or is_basic(card))
        and (not searched.types or bool(searched.types & subtypes(card)))
    )


def identity(kept: Kept) -> frozenset[str]:
    """Return the colours a commander-identity land makes in a list.

    They are a Commander list's commanders' colour identity, or its main deck's when it
    names no commander; another list's are none. A land that makes what an opponent's
    lands could makes the same: in a pod it counts, to the nearest whole land, as a
    source of any colour, and the identity's are the only colours the list's spells ask
    for.
    """
    if not commander(kept):
        return frozenset()
    held = [line.card for line in kept.lines if line.top == COMMANDER and line.card]
    if not held:
        held = [line.card for line in kept.lines if line.top == "main" and line.card]
    return frozenset(
        colour.upper()
        for card in held
        for colour in card.fields.get("color_identity") or ()
    )


def made(
    card: Card, lands: Sequence[Card], commanders: frozenset[str]
) -> frozenset[str]:
    """Return the mana a land makes in a list.

    Args:
        card: The land.
        lands: The list's lands, which a land that searches may find.
        commanders: What a commander-identity land makes in the list (``identity``).
    """
    text = card.fields.get("text") or ""
    if _IDENTITY.search(text) or _OPPONENTS.search(text):
        return commanders
    if _YOURS.search(text):
        return makes(card) - set(WUBRG)
    searched = search(card)
    if searched is not None and not makes(card):
        return frozenset().union(
            *(makes(other) for other in lands if finds(searched, other))
        )
    return makes(card)


def colours(kind: str) -> frozenset[str]:
    """Return what pays a kind: its colour, ``C``, or either colour of a hybrid pip."""
    return frozenset(kind.split("/"))


def _order(kind: str) -> tuple[int, list[int]]:
    return len(kind), [_ORDER.index(part) for part in kind.split("/")]


def requirement(cost: str | None) -> Requirement | None:
    """Read a card's mana cost into what the core's cost holds.

    Returns:
        The requirement, of mana value zero for a card with no cost; None for a cost
        with a pip the core cannot hold, or with more kinds than it takes.
    """
    generic = 0
    kinds: Counter[str] = Counter()
    for pip in _PIP.findall(front(cost)):
        parts = pip.split("/")
        if pip.isdigit():
            generic += int(pip)
        elif pip in _ORDER:
            kinds[pip] += 1
        elif "P" in parts:
            generic += 1
        elif len(parts) == 2 and all(part in WUBRG for part in parts):
            kinds["/".join(in_order(parts))] += 1
        elif pip not in ("X", "Y", "Z"):
            return None
    if len(kinds) > KINDS_HELD:
        return None
    return Requirement(
        generic, tuple(sorted(kinds.items(), key=lambda pair: _order(pair[0])))
    )


def mana_value(card: Card) -> int:
    """Return the mana value of a card's front face.

    For a cost the core cannot hold, return the catalog's.
    """
    need = requirement(card.fields.get("mana_cost"))
    return need.value if need is not None else int(card.fields.get("mana_value") or 0)


def label(made: Sequence[str] | frozenset[str]) -> str:
    """Name mana by its symbols in WUBRG order, then ``C``; ``none`` for nothing."""
    return "".join(symbol for symbol in _ORDER if symbol in made) or "none"


def written(need: Requirement) -> str:
    """Write a requirement as a cost: generic first, then each kind's pips."""
    pips = "".join(f"{{{kind}}}" * count for kind, count in need.kinds)
    return (f"{{{need.generic}}}" if need.generic or not pips else "") + pips
