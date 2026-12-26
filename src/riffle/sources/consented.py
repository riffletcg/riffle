"""The service's consented feeds: rows people chose to share with Riffle's database.

The rows are de-identified. The service keeps a feed in each area that holds such rows,
lists and play, and serves it a page at a time to the platform's read-only token alone.

A page is a JSON document whose ``items`` are the shared rows, each with its kind, the
version of its kind's schema, the version of the consent text it was shared under, a
contributor pseudonym, its fields, and when it was shared, and never a user id, a name,
or a handle. A page that is not the last has a ``next_page_token``; the next page is the
same address with that token as ``page_token``. The token names a place in the feed's
order, not a count of rows, so a row deleted between two pages moves no other.

Each reading reads a feed whole, first page to last, and the service deletes a
contributor's rows when they stop sharing them or erase their account. So once a run has
kept a whole reading, the store deletes every older page of that feed, and a withdrawn
row leaves the platform's captures. A page with no rows is kept too: it says that no one
shares anything now. Captures are kept privately, and a release publishes only
aggregates of them, cell by cell, where enough people make a cell up.

Asking the feed needs the service's read-only token in ``RIFFLE_CONSENTED_TOKEN``; its
value is never recorded. The definition is held until a collector holds the token.
"""

import os
from dataclasses import replace
from typing import Any
from urllib.parse import urlencode, urlsplit

from riffle.sources.contract import Feed, Fetched, Pages
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource

TOKEN = "RIFFLE_CONSENTED_TOKEN"  # noqa: S105


class Consented(FeedSource):
    """The service's consented feeds, lists and play, each a page at a time."""

    name = "consented"

    def feeds(self) -> list[Feed]:
        """List each feed's first page, then the further pages its kept pages name."""
        pages = [
            page for feed in self.definition.feeds for page in self.pages(feed.name)
        ]
        return [*self.definition.feeds, *pages, *self.definition.terms]

    def next_page(self, listed: Feed, page: Any) -> str | None:
        """Return the first page's address with the token a page gives for the next."""
        token = page.get("next_page_token") if isinstance(page, dict) else None
        if not isinstance(token, str):
            return None
        joined = "&" if urlsplit(listed.url).query else "?"
        return f"{listed.url}{joined}{urlencode({'page_token': token})}"

    def readings(self) -> list[Pages]:
        """List each feed's pages as its kept pages name them now."""
        return [self.paged(feed.name) for feed in self.definition.feeds]

    def headers(self, feed: Feed) -> dict[str, str]:
        """Return the platform's token, which every page is asked with."""
        return {"Authorization": f"Bearer {os.environ.get(TOKEN, '')}"}

    def fetch(self, feed: Feed) -> Fetched:
        """Ask for a page, or say why not when there is no token to ask with."""
        if not os.environ.get(TOKEN):
            return self.not_asked(feed, f"{TOKEN} holds no token to read the feed with")
        return super().fetch(feed)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a page of shared rows as JSON, keeping one with none."""
        return replace(self.read_json(feed, exchange, rows="items"), empty="")
