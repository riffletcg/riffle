"""Card data lookups.

Catalog is the interface; PostgresCatalog (store.postgres) is the real one.

Cards are named by card_id, Riffle's own ID for a card (a UUID, as text).
Prices, printings, and rules are looked up many at a time: a collection or a deck asks
for all of its cards in one call, not one call per card.
"""

from collections.abc import Collection
from datetime import date
from typing import Protocol

from riffle.models import CardRules, CardView, PricedPrinting, Prices, Printing


class Catalog(Protocol):
    """The card data every command reads."""

    def resolve(self, name: str) -> str | None:
        """Return the card_id a name resolves to, or None.

        The name may be the full name, the front face's, or the safe name as
        riffle.common.links writes it, in any case.
        """

    def name(self, card_id: str) -> str:
        """Return a card's name."""

    def prices(self, card_ids: Collection[str]) -> dict[str, Prices]:
        """Return each card's paper and cheapest MTGO prices; unknown IDs are left out.

        The paper price is its cheapest printing's that can be played, or its cheapest,
        for a card with none.
        """

    def price_printings(
        self, card_ids: Collection[str]
    ) -> dict[str, list[PricedPrinting]]:
        """Return each card's printings, to price it on a kept day as prices() does.

        Unknown IDs are left out.
        """

    def prices_day(self) -> date | None:
        """Return the day of the Scryfall prices held; None before the first load.

        That is the UTC date Scryfall published the bulk file it was loaded from.
        """

    def printings(self, scryfall_ids: Collection[str]) -> dict[str, Printing]:
        """Return the printings these Scryfall IDs name, by Scryfall ID.

        Unknown IDs are left out.
        """

    def printings_at(
        self, places: Collection[tuple[str, str]]
    ) -> dict[tuple[str, str], Printing]:
        """Return the printing at each (set code, collector number), keyed as asked.

        Set codes may be in any case.
        """

    def mtgo_name(self, card_id: str) -> str:
        """Return the name MTGO knows a card by."""

    def arena_rarity(self, card_id: str) -> str | None:
        """Return the lowest rarity the card has on Arena, or None if it's not on Arena.

        That rarity is the wildcard it costs.
        """

    def is_basic(self, card_id: str) -> bool:
        """Say whether a card is Plains, Island, Swamp, Mountain, Forest, or Wastes.

        Snow basics are not.
        """

    def rules(self, card_ids: Collection[str]) -> dict[str, CardRules]:
        """Return these cards' legalities, color identity, type line, and oracle text.

        Unknown IDs are left out.
        """

    def card_views(self, card_ids: Collection[str]) -> dict[str, CardView]:
        """Return each card's faces, and the printing its note pictures.

        Unknown IDs are left out.

        The picture is of a printing that comes without foil, preferring one that can be
        played, then not a promo, a plain frame, English, a high-resolution scan,
        released, the newest. A card printed only in foil has no picture.
        """
