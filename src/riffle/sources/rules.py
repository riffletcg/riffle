"""A publisher's rules documents, each found through a site page that links to it.

A publisher puts each version of a document at an address of its own and links to the
newest from a page of its site. The definition names those pages as feeds, and lists
each document under ``[[options.documents]]``: the feed it is kept under, the page that
links to it, a pattern its address matches, and the game, kind, and title the build
gives it. The provider reads the kept page for the address and asks for the document
there with the validator of its last capture, so an unchanged file costs no body. A page
that links to none of its documents holds nothing; a document is whole when it is a PDF
that ends as a PDF does, or a text file that is not a web page.
"""

import html
import re
from collections.abc import Mapping
from typing import Any
from urllib.parse import urljoin

from riffle.sources.contract import Feed, Fetched
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource

LINK = re.compile(r"""href\s*=\s*["']([^"']+)["']""", re.IGNORECASE)
PDF, PDF_END = b"%PDF-", b"%%EOF"
TAIL = 1024
"""How far from a PDF's end its end-of-file marker may be.

A writer may add a line or two after it."""
PAGE_END = b"</html>"


def address(page: bytes, base: str, pattern: str) -> str:
    """Return a page's first link matching a pattern whole; empty when none does.

    Args:
        page: The page's body.
        base: The page's own address, against which a relative link is read.
        pattern: A regular expression the document's whole address matches.
    """
    wanted = re.compile(pattern)
    for link in LINK.findall(page.decode(errors="replace")):
        whole = urljoin(base, html.unescape(link))
        if wanted.search(whole):
            return whole
    return ""


def document(body: bytes) -> Reading:
    """Read a document's file for wholeness.

    A PDF must end as one, and a text file must not be a page.
    """
    if not body.strip():
        return Reading(empty="the file is empty")
    if body.startswith(PDF):
        return Reading(
            missing=""
            if PDF_END in body[-TAIL:]
            else "the PDF is cut short: it has no end marker"
        )
    if body.lstrip()[:1] == b"<":
        return Reading(missing="it is a web page, not the document")
    return Reading()


class Rules(FeedSource):
    """A publisher's rules documents, each found through the page that links to it."""

    def listed(self) -> list[Mapping[str, Any]]:
        """Return the definition's documents, each with its feed, page, and pattern."""
        return list(self.definition.option("documents"))

    def feeds(self) -> list[Feed]:
        """List the pages, then each document a kept page is read for.

        The terms pages come last.
        """
        found = []
        for listed in self.listed():
            page = self.definition.feed(listed["index"])
            body = self.known.latest(page.name)
            if body is not None:
                url = address(body, page.url, listed["link"])
                found.append(
                    Feed(
                        listed["feed"],
                        url,
                        max_bytes=int(listed["max_bytes"]),
                        needs=page.name,
                    )
                )
        return [*self.definition.feeds, *found, *self.definition.terms]

    def fetch(self, feed: Feed) -> Fetched:
        """Ask for a feed.

        A document its page does not link to is not asked for, and says so.
        """
        if not feed.url:
            return self.not_asked(
                feed, f"{feed.needs} links to no address its pattern matches"
            )
        return super().fetch(feed)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a document for wholeness, and a page for its end.

        A page is also read for a link to one of its documents.
        """
        body = self.unpacked(feed, exchange)
        if any(listed["feed"] == feed.name for listed in self.listed()):
            return document(body)
        if PAGE_END not in body.lower():
            return Reading(missing="the page is cut short: it has no end tag")
        linked = [listed for listed in self.listed() if listed["index"] == feed.name]
        if not any(address(body, feed.url, listed["link"]) for listed in linked):
            return Reading(empty="the page links to none of its documents")
        return Reading()
