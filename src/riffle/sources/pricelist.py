"""A vendor's whole price list: one JSON document that says when it was made.

Card Kingdom and Mana Pool each publish their lists this way. The rows sit under
``data`` and the time the list was made is in the document's first few fields, so both
the stamp and an empty list can be read without parsing a document of tens of megabytes.
"""

from riffle.sources.contract import Feed, Stamp
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource


class PriceList(FeedSource):
    """A source whose feeds are whole price lists, each stamped by the vendor."""

    wrapper: tuple[bytes, bytes] | None = None
    """Markup the server sometimes wraps the document in."""

    def made(self, body: bytes) -> Stamp | None:
        """Return when the vendor says the list was made, from the document's start."""
        raise NotImplementedError

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a list: whole, empty, and when the vendor made it."""
        reading = self.read_json(feed, exchange, "data", self.made, self.wrapper)
        if reading.missing or reading.empty or reading.stamp is not None:
            return reading
        return Reading(
            note="the list does not say when it was made, so its headers and the fetch "
            "time do"
        )
