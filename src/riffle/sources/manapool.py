"""Mana Pool: its price lists for singles, variants, and sealed product.

Each list is served with an ETag, so every request is conditional and an unchanged list
costs no body. The list says when it was made, in UTC.
"""

from datetime import UTC

from riffle.common import times
from riffle.sources import bodies
from riffle.sources.contract import Stamp
from riffle.sources.pricelist import PriceList


class ManaPool(PriceList):
    """Mana Pool's price lists."""

    name = "manapool"

    def made(self, body: bytes) -> Stamp | None:
        """Return the list's ``meta.as_of``."""
        try:
            return Stamp(
                times.parse(bodies.first_object(body, "meta")["as_of"]).astimezone(UTC),
                "meta.as_of",
            )
        except (KeyError, TypeError, ValueError):
            return None
