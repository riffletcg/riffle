"""What each source's provider shares: asking via one client and settling the answer.

A provider module subclasses ``FeedSource`` and says only what is its own: which feeds
it has beyond the fixed ones, how to tell cheaply that a feed is new, and how to read a
successful answer for its stamp, for emptiness, and for anything missing.
"""

import json
from collections.abc import Callable, Sequence
from datetime import datetime, timedelta
from typing import Any

from riffle.common import times
from riffle.sources import bodies
from riffle.sources.contract import Check, Feed, Fetched, Known, Request, Stamp
from riffle.sources.definition import Definition
from riffle.sources.http import Client, Exchange, Undecodable, decoded
from riffle.sources.outcomes import Reading, settle
from riffle.sources.state import State

JSON = "application/json"


class Nothing:
    """A store that holds nothing yet."""

    def latest(self, feed: str) -> bytes | None:
        """Return no body: none is kept."""
        return None

    def made(self, feed: str) -> Sequence[datetime]:
        """Return no stamps: nothing is kept."""
        return ()

    def asked(self, feed: str) -> datetime | None:
        """Return no time: nothing was asked."""
        return None


class Source:
    """A source asked through one client, its state and the store's view handed in."""

    name: str = ""
    throttles: tuple[int, ...] = ()
    """Statuses, beyond 429, by which this source asks for a pause."""

    def __init__(
        self,
        definition: Definition,
        client: Client,
        state: State,
        known: Known | None = None,
        clock: Callable[[], datetime] = times.now,
    ) -> None:
        """Set up a source with its definition, client, state, and the store's view."""
        self.definition = definition
        self.client = client
        self.state = state
        self.known: Known = known if known is not None else Nothing()
        self.clock = clock

    def most(self, feed: Feed) -> int:
        """Return the most bytes a feed's body may unpack to."""
        return int(self.definition.options.get("unpacked_max_bytes", feed.max_bytes))

    def unpacked(self, feed: Feed, exchange: Exchange) -> bytes:
        """Return an answer's body after content decoding, bounded.

        Raises:
            Undecodable: The body is not whole in its encoding, or unpacks past the
                limit.
        """
        return decoded(exchange, self.most(feed))

    def kept(self, feed: str) -> Any:
        """Return a feed's newest kept body read as JSON.

        Return None when none is kept or it is not JSON.
        """
        body = self.known.latest(feed)
        try:
            return None if body is None else json.loads(body)
        except ValueError:
            return None

    def asked_within(self, feed: str, seconds: float) -> bool:
        """Say whether a feed was asked and answered within the last so many seconds."""
        asked = self.known.asked(feed)
        return asked is not None and self.clock() - asked < timedelta(seconds=seconds)

    def ask(
        self, feed: Feed, read: Callable[[Exchange], Reading], head: int | None = None
    ) -> Fetched:
        """Request a feed with its last capture's ETag, and settle the answer."""
        etag = self.state.etag(feed.name)
        exchange = self.client.ask(
            feed.url,
            accept=feed.accept,
            headers={"If-None-Match": etag} if etag and head is None else None,
            max_bytes=feed.max_bytes,
            head=head,
        )
        return self.settle(feed, exchange, read)

    def settle(
        self, feed: Feed, exchange: Exchange, read: Callable[[Exchange], Reading]
    ) -> Fetched:
        """Say what an exchange for a feed came to.

        Read a successful answer with the reader given.
        """

        def bounded(answered: Exchange) -> Reading:
            try:
                return read(answered)
            except Undecodable as e:
                return Reading(missing=str(e))

        last = self.state.digests.get(feed.name)
        return settle(exchange, feed, self.clock(), bounded, last, self.throttles)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a successful answer; by default whole and stamped by its headers."""
        return Reading()

    def reader(self, feed: Feed) -> Callable[[Exchange], Reading]:
        """Return the reader of a feed's successful answers."""
        return lambda answered: self.read(feed, answered)

    def served(self, feed: Feed, exchange: Exchange) -> Fetched:
        """Settle another's exchange with the source as a fetch of the feed would be.

        Nothing is sent and the state is left as it is.
        """
        return self.settle(feed, exchange, self.reader(feed))

    def not_asked(self, feed: Feed, why: str) -> Fetched:
        """Return a fetch that sent nothing, saying why, so the reason is on record."""
        refused = Exchange(Request("GET", feed.url, ()), refused=why)
        return settle(refused, feed, self.clock(), lambda answered: Reading())

    def read_json(
        self,
        feed: Feed,
        exchange: Exchange,
        rows: str,
        stamp: Callable[[bytes], Stamp | None] | None = None,
        wrapper: tuple[bytes, bytes] | None = None,
    ) -> Reading:
        """Read a JSON document with rows under one key: whole, empty, and when made."""
        body = bodies.unwrapped(self.unpacked(feed, exchange), wrapper)
        missing = bodies.json_problem(body)
        empty = ""
        if not missing:
            missing, empty = bodies.rows(body, rows)
        return Reading(stamp(body) if stamp and not missing else None, empty, missing)


class FeedSource(Source):
    """A feed source: its definition's fixed feeds.

    Each feed is asked conditionally and read as whole.
    """

    def feeds(self) -> list[Feed]:
        """List the definition's fixed feeds, its terms pages last."""
        return [*self.definition.feeds, *self.definition.terms]

    def is_terms(self, feed: Feed) -> bool:
        """Say whether a feed is one of the source's terms pages, kept as served."""
        return feed in self.definition.terms

    def check(self, feed: Feed) -> Check:
        """Say whether to fetch; by default always, as the fetch is conditional."""
        return Check(True, "asked with the validator of its last capture")

    def fetch(self, feed: Feed) -> Fetched:
        """Ask for a feed with one request and hand back the whole exchange."""
        return self.ask(feed, self.reader(feed))

    def reader(self, feed: Feed) -> Callable[[Exchange], Reading]:
        """Return the reader of a feed's successful answers.

        A terms page is whole as served.
        """
        return (
            (lambda answered: Reading())
            if self.is_terms(feed)
            else super().reader(feed)
        )

    def named(self, url: str) -> Feed | None:
        """Return the feed kept under an address, among those the source lists now."""
        return next((feed for feed in self.feeds() if feed.url == url), None)
