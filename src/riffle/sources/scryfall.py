"""Scryfall: its bulk files, named by an index, and its lists of sets and of migrations.

The index says where each bulk file is and when it was last made, so a file is asked for
only when the index shows a newer one than the store holds. The address comes from the
index and is asked only on a host the definition names. The set list and the migrations,
each a change Scryfall made to a printing's id, come a page at a time; each further page
is a feed of its own, named by the page before it, up to a limit of the list's own.
"""

from datetime import datetime
from typing import Any

from riffle.common import times
from riffle.sources import bodies
from riffle.sources.contract import Check, Feed, Fetched, Stamp
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import JSON, FeedSource

INDEX = "bulk-data"
PAGED = ("sets", "migrations")
"""The lists that come a page at a time."""
BULK = "bulk/"
BASIS = "the index's updated_at"


def entries(index: Any) -> dict[str, dict[str, Any]]:
    """Return the bulk index's entries by type, leaving out anything that is not one."""
    listed = index.get("data") if isinstance(index, dict) else None
    return {
        entry["type"]: entry
        for entry in listed or ()
        if isinstance(entry, dict) and isinstance(entry.get("type"), str)
    }


def address(entry: dict[str, Any]) -> str:
    """Return where a bulk file is: its line-per-card form when the index offers one."""
    for key in ("jsonl_download_uri", "download_uri"):
        if isinstance(entry.get(key), str):
            return str(entry[key])
    return ""


def updated(entry: dict[str, Any]) -> datetime | None:
    """Return when the index says a bulk file was last made."""
    try:
        return times.parse(entry["updated_at"])
    except (KeyError, TypeError, ValueError):
        return None


class Scryfall(FeedSource):
    """Scryfall's bulk files, set list, and migrations."""

    name = "scryfall"

    def _entry(self, feed: Feed) -> dict[str, Any]:
        return entries(self.kept(INDEX)).get(feed.name.removeprefix(BULK), {})

    def _pages(self, listed: str) -> list[Feed]:
        """List a paged list's further pages, each named by the page kept before it.

        List them up to the list's limit.
        """
        first = self.definition.feed(listed)
        pages: list[Feed] = []
        before = listed
        for number in range(2, int(self.definition.option(f"{listed}_pages_max")) + 1):
            page = self.kept(before)
            more = (
                isinstance(page, dict)
                and page.get("has_more")
                and page.get("next_page")
            )
            if not isinstance(more, str):
                break
            pages.append(
                Feed(f"{listed}/{number}", more, JSON, first.max_bytes, needs=before)
            )
            before = pages[-1].name
        return pages

    def feeds(self) -> list[Feed]:
        """List the index and paged lists, then each bulk file the index is kept for."""
        bulk: list[Feed] = []
        index = self.kept(INDEX)
        if index is not None:
            listed = entries(index)
            most = int(self.definition.option("bulk_max_bytes"))
            bulk = [
                Feed(
                    BULK + kind,
                    address(listed.get(kind, {})),
                    max_bytes=most,
                    needs=INDEX,
                )
                for kind in self.definition.option("bulk")
            ]
        pages = [page for listed in PAGED for page in self._pages(listed)]
        return [*self.definition.feeds, *bulk, *pages, *self.definition.terms]

    def check(self, feed: Feed) -> Check:
        """Say a bulk file is new unless the store holds the one the index describes."""
        made = updated(self._entry(feed)) if feed.name.startswith(BULK) else None
        if made is None:
            return super().check(feed)
        kept = self.known.made(feed.name)
        if kept and kept[-1] == made:
            return Check(
                False,
                f"the index says it was last made {times.stamp(made)}, which is kept",
            )
        return Check(
            True, f"the index says it was made {times.stamp(made)}", Stamp(made, BASIS)
        )

    def fetch(self, feed: Feed) -> Fetched:
        """Ask for a feed.

        A bulk file the index does not list is not asked for, and says so.
        """
        if feed.name.startswith(BULK) and not feed.url:
            return self.not_asked(
                feed, f"the bulk index lists no {feed.name.removeprefix(BULK)}"
            )
        return super().fetch(feed)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read the index or a list page as JSON, and a bulk file for wholeness only."""
        if not feed.name.startswith(BULK):
            return self.read_json(feed, exchange, rows="data")
        body = exchange.body or b""
        if exchange.header("Content-Encoding") or body[:2] == b"\x1f\x8b":
            problem = bodies.gzip_problem(body, self.most(feed))
        else:
            problem = bodies.json_problem(body)
        made = updated(self._entry(feed))
        stamp = None if made is None else Stamp(made, BASIS)
        return Reading(
            stamp, missing=f"the file is not whole: {problem}" if problem else ""
        )
