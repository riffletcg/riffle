"""A Magic card as the mana analyses read it: whether it is a land, what mana it makes, and its cost.

A card with faces is read by its front face: its cost and its type are the first face's, the
face it is cast or played by on curve. A cost is read pip by pip into a number of generic mana
and named kinds, the form the core's ``Cost`` takes: a coloured pip or ``{C}`` is a kind of its
own, and a hybrid pip such as ``{W/U}`` is a kind that every land making either colour can pay,
which keeps the core's matching of pips to lands exact. A Phyrexian pip is generic, since life
can pay it; X is nothing. A pip the core cannot hold, such as ``{2/W}`` or snow, leaves the
card out, and the analyses count it.
"""

import re
from collections import Counter
from collections.abc import Sequence
from dataclasses import dataclass

from riffle.build import registry
from riffle.lists import Card, Kept

WUBRG = ("W", "U", "B", "R", "G")
BASIC_NAMES = frozenset({"Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"})
SNOW = "Snow-Covered "
"""The five colours, in the order Magic writes them."""
RESOURCES = "resources"
"""The capability a game declares when its cards are paid for with resources."""
COLOURLESS = "C"
KINDS_HELD = 6
"""The most kinds a cost of the core may name."""
HAND = 7
_PIP = re.compile(r"\{([^}]*)\}")
_FACES = " // "
_ORDER = (*WUBRG, COLOURLESS)


@dataclass(frozen=True)
class Requirement:
    """A cost as the core reads it: generic mana and each named kind's count, in WUBRG order."""

    generic: int
    kinds: tuple[tuple[str, int], ...]

    @property
    def value(self) -> int:
        """Return its mana value: every pip counted once, X as nothing."""
        return self.generic + sum(count for _kind, count in self.kinds)


@dataclass(frozen=True)
class Entry:
    """One card of a list's main deck, its copies summed over the lines that hold it."""

    name: str
    copies: int
    card: Card | None


def games() -> set[str]:
    """Return the games whose curation file declares that their cards cost resources."""
    return {code for code, game in registry.read().games.items() if RESOURCES in game.capabilities}


def entries(kept: Kept) -> list[Entry]:
    """Return a list's main deck, one entry a card, in the order the list first names each."""
    copies: Counter[str] = Counter()
    first: dict[str, Entry] = {}
    for line in kept.lines:
        if line.top == "main":
            key = line.item_id or f"unmatched:{line.name}"
            copies[key] += line.count
            first.setdefault(key, Entry(line.name, 0, line.card))
    return [Entry(each.name, copies[key], each.card) for key, each in first.items()]


def front(text: str | None) -> str:
    """Return the first face of a card's text, such as its cost or its type line."""
    return (text or "").split(_FACES)[0]


def types(card: Card) -> str:
    """Return the types of a card's front face, before the dash that leads its subtypes."""
    return front(card.fields.get("type") or card.extra.get("type_line")).split("—")[0]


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
    """Say whether a card is a basic land that is not snow-covered, which everyone owns."""
    kind = types(card) if card is not None else name
    return is_basic(card, name) and "Snow" not in kind


def makes(card: Card) -> frozenset[str]:
    """Return the mana a card makes, as the catalog gives it: colours and ``C``."""
    return frozenset(card.extra.get("produced_mana") or ())


def colours(kind: str) -> frozenset[str]:
    """Return the mana that pays a kind: its colour, ``C``, or either colour of a hybrid pip."""
    return frozenset(kind.split("/"))


def _order(kind: str) -> tuple[int, list[int]]:
    return len(kind), [_ORDER.index(part) for part in kind.split("/")]


def requirement(cost: str | None) -> Requirement | None:
    """Read a card's mana cost into what the core's cost holds.

    Returns:
        The requirement, of mana value zero for a card with no cost; None for a cost with a
        pip the core cannot hold, or with more kinds than it takes.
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
            kinds["/".join(colour for colour in WUBRG if colour in parts)] += 1
        elif pip not in ("X", "Y", "Z"):
            return None
    if len(kinds) > KINDS_HELD:
        return None
    return Requirement(generic, tuple(sorted(kinds.items(), key=lambda pair: _order(pair[0]))))


def mana_value(card: Card) -> int:
    """Return the mana value of a card's front face; the catalog's, for a cost the core cannot hold."""
    need = requirement(card.fields.get("mana_cost"))
    return need.value if need is not None else int(card.fields.get("mana_value") or 0)


def label(made: Sequence[str] | frozenset[str]) -> str:
    """Name a set of mana by its symbols in WUBRG order, then ``C``; ``none`` for nothing."""
    return "".join(symbol for symbol in _ORDER if symbol in made) or "none"


def written(need: Requirement) -> str:
    """Write a requirement as a cost: generic first, then each kind's pips."""
    pips = "".join(f"{{{kind}}}" * count for kind, count in need.kinds)
    return (f"{{{need.generic}}}" if need.generic or not pips else "") + pips
