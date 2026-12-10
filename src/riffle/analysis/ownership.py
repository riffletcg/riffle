"""Own / buy: the copies a deck plays against the copies owned.

Two states only. Owned means scanned into ManaBox.
"""

from collections import Counter
from dataclasses import dataclass

from riffle.models import Deck
from riffle.store import Catalog

OWN, BUY = "own", "buy"
# Told apart by shape, not colour, so they read the same in any terminal and to any
# eyes.
MARK = {OWN: "✓", BUY: "○"}
RARITIES = ("mythic", "rare", "uncommon", "common")


@dataclass
class Row:
    """One card of a deck: the copies it plays and the copies owned."""

    card_id: str
    name: str
    needed: int
    """The copies the deck plays."""
    owned: int
    """The copies owned, anywhere."""

    @property
    def status(self) -> str:
        """Return ``own`` when every copy the deck plays is owned, else ``buy``."""
        return OWN if self.owned >= self.needed else BUY

    @property
    def shortfall(self) -> int:
        """Return the copies still to buy."""
        return max(0, self.needed - self.owned)

    @property
    def partial(self) -> bool:
        """Say whether some copies are owned and not all."""
        return 0 < self.owned < self.needed


def diff(deck: Deck, owned: Counter[str], catalog: Catalog) -> list[Row]:
    """Return a row a card of a deck, the cards to buy first.

    Plain basics always count as owned.

    The deck's names are resolved already, by ``resolve_deck``.
    """
    needed: Counter[str] = Counter()
    for e in deck.entries:
        if e.card_id:
            needed[e.card_id] += e.quantity
    rows = [
        Row(
            card_id,
            catalog.name(card_id),
            n,
            n if catalog.is_basic(card_id) else owned.get(card_id, 0),
        )
        for card_id, n in needed.items()
    ]
    return sorted(rows, key=lambda r: (r.status != BUY, r.name))


def summary(rows: list[Row]) -> dict[str, int]:
    """Return how many cards are owned and how many are to buy."""
    out = {OWN: 0, BUY: 0}
    for r in rows:
        out[r.status] += 1
    return out


def wildcards(rows: list[Row], catalog: Catalog) -> dict[str, int]:
    """Arena wildcards the shortfall needs, by rarity; "not on Arena" for the rest."""
    out = dict.fromkeys(RARITIES, 0) | {"not on Arena": 0}
    for r in rows:
        if r.status == BUY:
            out[catalog.arena_rarity(r.card_id) or "not on Arena"] += r.shortfall
    return out
