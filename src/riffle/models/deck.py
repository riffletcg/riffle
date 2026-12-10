"""A decklist: its cards, each on its board, and the note it came from."""

from dataclasses import dataclass, field
from typing import Any


@dataclass
class DeckEntry:
    """One line of a decklist: a card and how many."""

    name: str
    """As written; for display only."""
    quantity: int
    board: str = "main"
    """The board it's on: commander, main, sideboard, or companion."""
    # A pinned printing, if the list had one.
    set_code: str | None = None
    collector_number: str | None = None
    card_id: str | None = None
    """Riffle's card ID, filled by resolve()."""


@dataclass
class Deck:
    """A decklist and its note's frontmatter."""

    slug: str
    entries: list[DeckEntry] = field(default_factory=list)
    meta: dict[str, Any] = field(default_factory=dict)
    """The note's frontmatter."""

    @property
    def format(self) -> str:
        """Return the deck's format, commander when its note names none."""
        return str(self.meta.get("format", "commander"))

    def count(self) -> int:
        """Return how many cards the deck holds, every board counted."""
        return sum(e.quantity for e in self.entries)

    def board(self, name: str) -> list[DeckEntry]:
        """Return the entries on one board."""
        return [e for e in self.entries if e.board == name]
