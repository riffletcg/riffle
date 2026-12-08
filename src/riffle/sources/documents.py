"""A source whose feeds are whole JSON documents at fixed addresses, each listing rows.

A data set kept in a repository is served this way: one file per kind of row, replaced
whenever its keeper changes it, with no time in it of when it was made. Each request is
conditional, so an unchanged file costs no body, and the answer's headers and the time
it was fetched stamp it.
"""

import json

from riffle.sources import bodies
from riffle.sources.contract import Feed
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource


class Documents(FeedSource):
    """A source whose feeds are lists of rows, each a whole JSON document."""

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a document: whole when it opens and closes as a list.

        The reading is empty when the document holds no rows.
        """
        body = self.unpacked(feed, exchange).strip()
        missing = bodies.json_problem(body)
        if missing:
            return Reading(missing=missing)
        if not body.startswith(b"["):
            return Reading(missing="it is not a list of rows")
        # A file that holds rows is far larger than one that holds none, so only a small
        # one is read.
        if len(body) <= bodies.SMALL:
            try:
                held = json.loads(body)
            except ValueError:
                return Reading(missing="it is not JSON")
            if not held:
                return Reading(empty="it holds no rows")
        return Reading()
