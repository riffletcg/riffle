"""Cardmarket: a price guide and two product lists for each game it sells.

Games are numbered. The definition names the numbers known; the few numbers after the
highest are asked for now and then, so a game the marketplace adds is noticed. A file
the marketplace has never served answers with a refusal, which is an empty answer. The
same refusal for a file kept before is not: something changed, and the answer says so.
"""

from riffle.common import times
from riffle.sources import bodies
from riffle.sources.contract import Check, Feed, Stamp
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import JSON, FeedSource

GUIDE = "price-guide"
ROWS = {
    GUIDE: "priceGuides",
    "products-singles": "products",
    "products-nonsingles": "products",
}


class Cardmarket(FeedSource):
    """Cardmarket's price guides and product lists."""

    name = "cardmarket"

    def _feed(self, kind: str, game: int | str) -> Feed:
        name = f"{kind}/{game}"
        url = self.definition.option("addresses")[kind].format(game=game)
        refused = (404,) if self.known.made(name) else (403, 404)
        return Feed(
            name,
            url,
            JSON,
            int(self.definition.option("file_max_bytes")),
            kind=kind,
            absent=refused,
        )

    def _games(self) -> list[int | str]:
        return list(self.definition.option("games").values())

    def _unknown(self, feed: Feed) -> bool:
        """Say whether a feed is for a number the definition names no game for."""
        return feed.name.rpartition("/")[2] not in {str(game) for game in self._games()}

    def feeds(self) -> list[Feed]:
        """List each known game's three files, then the guides of later numbers.

        Later numbers are those after the highest known game.
        """
        highest = max(game for game in self._games() if isinstance(game, int))
        after = range(
            highest + 1, highest + 1 + int(self.definition.option("look_past"))
        )
        files = [self._feed(kind, game) for game in self._games() for kind in ROWS]
        return [
            *files,
            *(self._feed(GUIDE, game) for game in after),
            *self.definition.terms,
        ]

    def check(self, feed: Feed) -> Check:
        """Say a number with no known game is asked for only now and then."""
        every = self.definition.option("look_every_seconds")
        if (
            not self.is_terms(feed)
            and self._unknown(feed)
            and self.asked_within(feed.name, every)
        ):
            return Check(
                False, "no game is known under this number, and it was asked lately"
            )
        return super().check(feed)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a file's rows and the time the marketplace made it."""

        def made(body: bytes) -> Stamp | None:
            try:
                return Stamp(
                    times.parse(bodies.leading_fields(body)["createdAt"]), "createdAt"
                )
            except (KeyError, TypeError, ValueError):
                return None

        reading = self.read_json(feed, exchange, ROWS[feed.kind], made)
        if self._unknown(feed) and not reading.missing and not reading.empty:
            number = feed.name.rpartition("/")[2]
            return Reading(
                reading.stamp,
                note=f"a game the definition does not name is sold as number {number}",
            )
        return reading
