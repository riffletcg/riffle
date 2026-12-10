"""Card Kingdom: its price lists for single cards and for sealed product.

The lists carry no validator, so a request cannot be made conditional. Instead the first
few kilobytes are asked for and the connection closed: they hold the time the list was
made, and the whole list is fetched only when that time is not the kept one. The time
names no zone; the definition says which zone it is read in, and the stamp's basis says
so.
"""

from datetime import UTC, datetime, timedelta
from zoneinfo import ZoneInfo

from riffle.sources import bodies
from riffle.sources.contract import Check, Feed, Stamp
from riffle.sources.http import Undecodable, decoded
from riffle.sources.outcomes import Reading, settle
from riffle.sources.pricelist import PriceList


def local(text: object, zone: str) -> Stamp | None:
    """Read a zone-less time as a time in the zone given, saying so in its basis."""
    try:
        at = datetime.fromisoformat(str(text))
    except ValueError:
        return None
    if at.tzinfo is not None:
        return Stamp(at.astimezone(UTC), "meta.created_at")
    place = ZoneInfo(zone)
    early, late = at.replace(tzinfo=place, fold=0), at.replace(tzinfo=place, fold=1)
    basis = f"meta.created_at, which names no zone, read as {zone}"
    if early.utcoffset() != late.utcoffset():
        # The hour happens twice when clocks go back, or never when they go forward.
        basis += ", in an hour the clocks changed: the earlier reading is taken"
    return Stamp(min(early.astimezone(UTC), late.astimezone(UTC)), basis)


class CardKingdom(PriceList):
    """Card Kingdom's price lists."""

    name = "cardkingdom"
    wrapper = (b"<html><head></head><body>", b"</body></html>")

    def made(self, body: bytes) -> Stamp | None:
        """Return the list's ``meta.created_at`` in the zone the definition gives."""
        created = bodies.first_object(body, "meta").get("created_at")
        return local(created, self.definition.option("zone"))

    def check(self, feed: Feed) -> Check:
        """Ask for the start of a list and say whether it was made since the kept one.

        A start that cannot be read is not followed by a fetch: the failed exchange is
        handed back to be recorded, so a pause the source asked for is honoured.
        """
        if self.is_terms(feed):
            return super().check(feed)
        exchange = self.client.ask(
            feed.url, accept=feed.accept, max_bytes=feed.max_bytes, head=bodies.HEAD
        )
        if exchange.status != 200:
            peek = settle(
                exchange,
                feed,
                self.clock(),
                lambda answered: Reading(),
                None,
                self.throttles,
            )
            return Check(
                False,
                f"its start could not be read: {peek.detail or peek.outcome}",
                fetched=peek,
            )
        try:
            start = (
                decoded(exchange, bodies.HEAD, partial=True)
                .lstrip()
                .removeprefix(self.wrapper[0])
            )
        except Undecodable:
            start = b""
        stamp = self.made(start)
        if stamp is None:
            return Check(True, "its start does not say when it was made")
        slack = timedelta(seconds=self.definition.option("stamp_slack_seconds"))
        if stamp.at - self.clock() > slack:
            return Check(
                True,
                "it says it was made in the future, so the whole list is read",
                stamp,
            )
        kept = self.known.made(feed.name)
        if kept and kept[-1] == stamp.at:
            return Check(False, "the list made then is kept", stamp)
        return Check(True, "its start names a time that is not kept", stamp)
