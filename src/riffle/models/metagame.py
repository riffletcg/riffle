"""Represent event results and the decklists played in them."""

import hashlib
from dataclasses import dataclass, field
from typing import Any


@dataclass
class Card:
    """A card in a decklist and how many copies it plays."""

    name: str
    qty: int


@dataclass
class MtgoDeck:
    """One player's decklist in an event, with how it finished."""

    player: str
    main: list[Card] = field(default_factory=list)
    side: list[Card] = field(default_factory=list)
    rank: int | None = None
    """The final standing (challenges, showcases)."""
    record: str | None = None
    """The record, "5-0" for leagues."""

    @property
    def fingerprint(self) -> str:
        """Return the same value for the same 75.

        The 75 is main and side, in any order, with any printing split.

        Groups identical lists without dropping any: a list that 5-0s twice counts
        twice.
        """

        def part(cards: list[Card]) -> str:
            return "|".join(sorted(f"{c.name.lower()}:{c.qty}" for c in cards))

        listed = f"{part(self.main)}||{part(self.side)}".encode()
        return hashlib.sha1(listed, usedforsecurity=False).hexdigest()[:12]

    def to_text(self) -> str:
        """Return the deck as MTGO .txt, readable by `riffle own`.

        It is the main deck, a blank line, then the sideboard.
        """
        lines = [f"{c.qty} {c.name}" for c in self.main]
        if self.side:
            lines += [""] + [f"{c.qty} {c.name}" for c in self.side]
        return "\n".join(lines) + "\n"


@dataclass
class Event:
    """One event's results: what it was, when, and every deck played in it."""

    slug: str
    event_id: str
    name: str
    """For example "modern-challenge-32"."""
    format: str
    """For example "modern"."""
    kind: str
    """One of riffle.ingest.mtgo.pages.KINDS."""
    date: str
    """An ISO date."""
    decks: list[MtgoDeck] = field(default_factory=list)

    @classmethod
    def from_dict(cls, d: dict[str, Any]) -> "Event":
        """Read an event back from the dictionary its JSON file holds."""
        decks = [
            MtgoDeck(
                player=x["player"],
                main=[Card(**c) for c in x["main"]],
                side=[Card(**c) for c in x["side"]],
                rank=x.get("rank"),
                record=x.get("record"),
            )
            for x in d["decks"]
        ]
        return cls(**{**d, "decks": decks})
