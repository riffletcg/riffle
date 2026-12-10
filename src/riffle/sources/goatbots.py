"""GoatBots: zips of the day's prices, of card definitions, and of each past year.

A zip is whole when every file in it is intact, no file unpacks past the limit, and it
holds what it exists to carry. The day's prices are stamped by the date in the price
file's name. The source has served its files from more than one folder: after an answer
that a file is not there, the next request tries the next address the definition gives.
A year's archive is asked for until it is kept to the year's last day, and no year is
asked for past the first the source has none for, which is asked again now and then.
"""

import re
from datetime import UTC, date, datetime, time

from riffle.sources import bodies
from riffle.sources.contract import Check, Feed, Fetched, Stamp
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource

PRICES = "price-history"
CARDS = "card-definitions"
YEAR = "price-history/"
PRICE_FILE = re.compile(r"price-history-(\d{4}-\d{2}-\d{2})\.txt")
CARD_FILE = "card-definitions.txt"
NOTHING = (b"", b"{}", b"[]")


def price_days(names: list[str]) -> dict[date, str]:
    """Return each price file of a zip by the day its name gives."""
    days: dict[date, str] = {}
    for name in names:
        found = PRICE_FILE.fullmatch(name)
        try:
            if found:
                days[date.fromisoformat(found.group(1))] = name
        except ValueError:
            pass
    return days


class Goatbots(FeedSource):
    """GoatBots' price and card files."""

    name = "goatbots"

    def _address(self, file: str) -> str:
        """Return a file's address under the folder in use now."""
        bases = self.definition.option("bases")
        return f"{bases[self.state.sweep.get('base', 0) % len(bases)]}/{file}"

    def _years(self) -> list[int]:
        """List the years whose archives are asked for.

        They go back to the first year the source has none for.
        """
        years = []
        for year in range(
            self.clock().year, int(self.definition.option("first_year")) - 1, -1
        ):
            years.append(year)
            if f"{YEAR}{year}" in self.state.empties:
                break
        return years

    def feeds(self) -> list[Feed]:
        """List the day's prices, the card definitions, and each year's archive.

        The archives come newest first.
        """
        most = int(self.definition.option("file_max_bytes"))
        return [
            Feed(PRICES, self._address(f"{PRICES}.zip"), max_bytes=most),
            Feed(CARDS, self._address(f"{CARDS}.zip"), max_bytes=most),
            *(
                Feed(
                    f"{YEAR}{year}",
                    self._address(f"{PRICES}-{year}.zip"),
                    max_bytes=most,
                )
                for year in self._years()
            ),
            *self.definition.terms,
        ]

    def check(self, feed: Feed) -> Check:
        """Say a year's archive is asked for now and then.

        It is asked for until it is kept to the year's last day.
        """
        if not feed.name.startswith(YEAR):
            return super().check(feed)
        year = int(feed.name.removeprefix(YEAR))
        kept = self.known.made(feed.name)
        if kept and kept[-1].date() >= date(year, 12, 31):
            return Check(False, "the year's archive is kept to its last day")
        if self.asked_within(feed.name, self.definition.option("year_every_seconds")):
            return Check(False, "asked lately, and a year's archive changes slowly")
        return super().check(feed)

    def fetch(self, feed: Feed) -> Fetched:
        """Ask for a file; when the source has none there, the next try is elsewhere."""
        fetched = super().fetch(feed)
        if fetched.status == 404 and feed.name in (PRICES, CARDS):
            self.state.sweep["base"] = self.state.sweep.get("base", 0) + 1
        return fetched

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a zip: intact and holding what it should.

        For the day's prices, also read which day they are for.
        """
        archive = bodies.open_zip(exchange.body or b"")
        if archive is None:
            return Reading(missing="it is not a zip")
        with archive:
            most = self.most(feed)
            damage = bodies.zip_damage(archive, most)
            if damage:
                return Reading(missing=damage)
            if feed.name == CARDS:
                wanted = [CARD_FILE] if CARD_FILE in archive.namelist() else []
            else:
                wanted = list(price_days(archive.namelist()).values())
            if not wanted:
                kind = "card" if feed.name == CARDS else "price"
                return Reading(
                    missing=f"it holds no {kind} file, only {bodies.held(archive)}"
                )
            if feed.name.startswith(YEAR):
                return self._year(
                    int(feed.name.removeprefix(YEAR)), price_days(archive.namelist())
                )
            newest = max(wanted)
            content = bodies.zip_entry(archive, newest, most)
        if isinstance(content, str):
            return Reading(missing=content)
        empty = f"{newest} holds nothing" if content.strip() in NOTHING else ""
        if feed.name == CARDS:
            return Reading(empty=empty)
        day = datetime.combine(max(price_days([newest])), time(), UTC)
        note = (
            f"it holds {len(wanted):,} price files; the newest stamps it"
            if len(wanted) > 1
            else ""
        )
        return Reading(Stamp(day, "the price file's name"), empty, note=note)

    def _year(self, year: int, days: dict[date, str]) -> Reading:
        """Read a year's archive: its days are that year's.

        A year that is over runs to its end.
        """
        ours = sorted(day for day in days if day.year == year)
        if not ours:
            return Reading(missing=f"it holds no price file of {year}")
        stamp = Stamp(
            datetime.combine(ours[-1], time(), UTC), "the newest price file's name"
        )
        over = year < self.clock().year
        if over and ours[-1] != date(year, 12, 31):
            return Reading(
                stamp,
                note=f"the year is over and its archive ends at {ours[-1]}: it is kept "
                "as it is",
            )
        return Reading(stamp)
