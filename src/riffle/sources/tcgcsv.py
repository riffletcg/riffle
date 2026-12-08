"""tcgcsv: a daily copy of a marketplace's catalogue, one small file per set.

The source says once a day when it last rebuilt its files. Its categories list the
games, each category's groups list the sets, and each set has a price file and a product
file. Feeds are named by the source's own numbers, which never collide. The games the
definition names come first, so a day's budget reaches them before the rest. Prices come
before products, since a day's budget of requests may not reach both: a price is gone
tomorrow and a product is not. Products are asked in the order new sets, sets the source
says changed, then sets not asked for a while.
"""

from datetime import UTC, datetime
from typing import Any

from riffle.common import times
from riffle.sources.contract import Check, Feed, Stamp
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import JSON, FeedSource

BUILT = "last-updated"
CATEGORIES = "categories"
PRICES = "prices"
PRODUCTS = "products"
NEW, CHANGED, AGED, LATELY = range(4)
WHY = {
    NEW: "its set was never kept",
    CHANGED: "the source says its set changed",
    AGED: "it was not asked for a while",
    LATELY: "kept, unchanged, and asked lately",
}


def results(doc: Any) -> list[dict[str, Any]]:
    """Return the rows of one of the source's answers, skipping anything not a row."""
    rows = doc.get("results") if isinstance(doc, dict) else None
    return [row for row in rows or () if isinstance(row, dict)]


def modified(group: dict[str, Any]) -> Stamp | None:
    """Return when the source says a set last changed.

    The source names no zone. The time is read as UTC and its basis says so: it is used
    to tell that a set changed, which holds whatever the zone is.
    """
    try:
        at = datetime.fromisoformat(group["modifiedOn"])
    except (KeyError, TypeError, ValueError):
        return None
    if at.tzinfo is None:
        return Stamp(
            at.replace(tzinfo=UTC),
            "the set's modifiedOn, which names no zone, read as UTC",
        )
    return Stamp(at.astimezone(UTC), "the set's modifiedOn")


class Tcgcsv(FeedSource):
    """tcgcsv's categories, groups, prices, and products."""

    name = "tcgcsv"

    def _groups(self, category: str) -> dict[str, dict[str, Any]]:
        """Return a category's kept groups by their number."""
        return {
            str(group["groupId"]): group
            for group in results(self.kept(f"{category}/groups"))
            if isinstance(group.get("groupId"), int)
        }

    def _group(self, feed: Feed) -> dict[str, Any]:
        category, group, _v = feed.name.split("/")
        return self._groups(category).get(group, {})

    def _built(self) -> datetime | None:
        """Return when the source last rebuilt its files, from its kept statement."""
        body = self.known.latest(BUILT)
        try:
            return None if body is None else times.parse(body.decode().strip())
        except ValueError:
            return None

    def _rank(self, feed: Feed, group: dict[str, Any]) -> int:
        """Place a product file: new, changed, aged, or asked lately."""
        kept = self.known.made(feed.name)
        if not kept:
            return NEW
        changed = modified(group)
        if changed is not None and kept[-1] != changed.at:
            return CHANGED
        lately = self.asked_within(
            feed.name, self.definition.option("products_max_age_seconds")
        )
        return LATELY if lately else AGED

    def feeds(self) -> list[Feed]:
        """List fixed feeds, category groups, every price file, then product files."""
        base = self.definition.option("base")
        most = int(self.definition.option("file_max_bytes"))
        skip = set(self.definition.option("skip_categories"))
        groups: list[Feed] = []
        prices: list[Feed] = []
        products: list[tuple[int, int, Feed]] = []
        first = self.definition.option("first_categories")
        categories = results(self.kept(CATEGORIES))
        # Sorting is stable: the named games lead in the order named, the rest as
        # listed.
        categories.sort(
            key=lambda row: (
                first.index(row["name"]) if row.get("name") in first else len(first)
            )
        )
        for row in categories:
            category = row.get("categoryId")
            if isinstance(category, int) and category not in skip:
                listing = f"{category}/groups"
                groups.append(
                    Feed(listing, f"{base}/{listing}", JSON, most, CATEGORIES, "groups")
                )
                for number, group in self._groups(str(category)).items():
                    path = f"{category}/{number}"
                    for kind in (PRICES, PRODUCTS):
                        feed = Feed(
                            f"{path}/{kind}",
                            f"{base}/{path}/{kind}",
                            JSON,
                            most,
                            listing,
                            kind,
                        )
                        if kind == PRICES:
                            prices.append(feed)
                        else:
                            products.append(
                                (self._rank(feed, group), len(products), feed)
                            )
        ordered = [
            feed for _rank, _at, feed in sorted(products, key=lambda entry: entry[:2])
        ]
        return [
            *self.definition.feeds,
            *groups,
            *prices,
            *ordered,
            *self.definition.terms,
        ]

    def check(self, feed: Feed) -> Check:
        """Say whether a file is worth a request today.

        A product file is, when new, changed, or aged. Any other file is asked once
        after each time the source rebuilds: its own statement of when is always asked.
        """
        if feed.kind == PRODUCTS:
            rank = self._rank(feed, self._group(feed))
            return Check(rank != LATELY, WHY[rank])
        built = self._built()
        asked = self.known.asked(feed.name)
        if (
            feed.name != BUILT
            and built is not None
            and asked is not None
            and asked >= built
        ):
            return Check(False, "asked since the source last rebuilt its files")
        return super().check(feed)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read the source's statement of when it rebuilt, or a file's rows."""
        if feed.name == BUILT:
            text = self.unpacked(feed, exchange).decode(errors="replace").strip()
            try:
                return Reading(Stamp(times.parse(text), "the source's own statement"))
            except ValueError:
                return Reading(missing=f"it is not a time: {text[:40]!r}")
        if feed.kind == PRODUCTS:
            return self.read_json(
                feed, exchange, "results", lambda body: modified(self._group(feed))
            )
        return self.read_json(feed, exchange, "results")
