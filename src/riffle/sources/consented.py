"""The service's consented feed: rows people chose to share with Riffle's database.

The rows are de-identified.

Each page of the feed is a JSON document whose ``rows`` are the shared rows, each with
its kind, the version of the consent text it was shared under, a contributor pseudonym,
and its fields, and never a user id, a name, or a handle. Its captures are kept
privately, and a release publishes only aggregates of them, cell by cell, where enough
people make a cell up.

Asking the feed needs the service's read-only token, which no collector holds yet, so
the definition is held until the service serves it.
"""

from riffle.sources.contract import Feed
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource


class Consented(FeedSource):
    """The service's consented feed."""

    name = "consented"

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a page of shared rows as JSON."""
        return self.read_json(feed, exchange, rows="rows")
