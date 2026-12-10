"""What the capture tests share.

That is a clock, a collect run over a made-up site, and a feed a source.

The clock moves only when something waits. Each source has one feed, with the pages a
run needs to reach it.
"""

import shutil
from dataclasses import dataclass, field, replace
from datetime import datetime, timedelta
from pathlib import Path

import httpx

from riffle import captures
from riffle.captures import places
from riffle.captures.collecting import Collected
from riffle.captures.writing import COLLECTOR, OWNER, Writer
from riffle.common import files
from riffle.sources.contract import Fetched, Outcome, Request, Stamp
from riffle.sources.http import Client
from tests.providers import (
    test_cardkingdom,
    test_cardmarket,
    test_goatbots,
    test_manapool,
    test_mtgjson,
    test_mtgo,
    test_scryfall,
    test_tcgcsv,
)
from tests.providers.support import NOW, Site, defined

DAY = timedelta(days=1)


class Clock:
    """A clock that stands still until something waits."""

    def __init__(self, now: datetime = NOW) -> None:
        self.now = now
        self.waits: list[float] = []

    def __call__(self) -> datetime:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.waits.append(seconds)
        self.now += timedelta(seconds=seconds)


@dataclass(frozen=True)
class Target:
    """One feed: where it is served, a body it keeps, and the pages that lead to it."""

    source: str
    feed: str
    url: str
    whole: bytes
    pages: dict[str, bytes] = field(default_factory=dict)

    def site(self, page=None) -> Site:
        """Build the source's site, with the target's own page as given, or whole."""
        return Site({**self.pages, self.url: self.whole if page is None else page})


TCGCSV = test_tcgcsv.BASE
TARGETS = {
    target.source: target
    for target in (
        Target(
            "cardkingdom", "pricelist", test_cardkingdom.URL, test_cardkingdom.WHOLE
        ),
        Target(
            "cardmarket", "price-guide/1", test_cardmarket.URL, test_cardmarket.WHOLE
        ),
        Target("goatbots", "price-history", test_goatbots.URL, test_goatbots.WHOLE),
        Target("manapool", "singles", test_manapool.URL, test_manapool.WHOLE),
        Target(
            "mtgjson",
            "BuildManifest.json",
            f"{test_mtgjson.BASE}/BuildManifest.json",
            test_mtgjson.MANIFEST,
        ),
        Target(
            "mtgo",
            "index/2026-12",
            test_mtgo.DECEMBER,
            test_mtgo.INDEX,
            {
                test_mtgo.ITEM.url: test_mtgo.WHOLE,
                f"{test_mtgo.BASE}/decklist/{test_mtgo.CHALLENGE}": test_mtgo.WHOLE,
            },
        ),
        Target(
            "scryfall",
            test_scryfall.BULK,
            test_scryfall.FILE_URL,
            test_scryfall.WHOLE,
            {
                test_scryfall.INDEX_URL: test_scryfall.index(),
                test_scryfall.RULINGS_URL: test_scryfall.RULINGS,
            },
        ),
        Target(
            "tcgcsv",
            test_tcgcsv.PRICES,
            test_tcgcsv.URL,
            test_tcgcsv.WHOLE,
            {
                "https://tcgcsv.com/last-updated.txt": b"2026-12-02T08:00:00+0000\n",
                f"{TCGCSV}/categories": test_tcgcsv.CATEGORIES,
                f"{TCGCSV}/1/groups": test_tcgcsv.GROUPS,
            },
        ),
    )
}


def collect(
    name: str,
    site: Site,
    root: Path,
    clock: Clock | None = None,
    described=None,
    **more,
) -> Collected:
    """Run a source's collect loop once over a made-up site."""
    clock = clock or Clock()
    described = described or defined(name)
    client = Client(described.hosts, transport=httpx.MockTransport(site), clock=clock)
    try:
        return captures.collect(
            described, root=root, client=client, clock=clock, sleep=clock.sleep, **more
        )
    finally:
        client.close()


def fetched(url: str, body: bytes, made: datetime, headers=()) -> Fetched:
    """Build a whole exchange that kept a body."""
    request = Request("GET", url, (("Accept", "*/*"),))
    return Fetched(
        request,
        "HTTP/1.1 200 OK",
        tuple(headers),
        body,
        Stamp(made, "fetched"),
        Outcome.LIST,
    )


def keep(root: Path, target: Target, at: datetime, body: bytes | None = None) -> None:
    """Put a capture of a target's feed in the store as an earlier run would have."""
    with Writer(
        files.layout(root), target.source, defined(target.source).store, COLLECTOR
    ) as writer:
        body = target.whole if body is None else body
        writer.exchange(target.feed, fetched(target.url, body, at), at, at)


def last(done: Collected, feed: str):
    """Return the run's last attempt on a feed."""
    return [attempt for attempt in done.attempts if attempt.feed == feed][-1]


FIXTURE = Path(__file__).parents[2] / "fixtures" / "captures" / "store"
"""A small store kept in the repository, so every later reader is run against files an
earlier writer made. ``python -m tests.unit.captures.support`` builds it again."""
LIST = "https://lists.example/prices"
OCTOBER = datetime(2026, 10, 31, 23, 30, tzinfo=NOW.tzinfo)
# {"prices": [1, 2, 3]} gzipped as Python 3.13 and later write it; 3.12 names the system
# in the header.
PACKED = bytes.fromhex(
    "1f8b08000000000002ffab562a28ca4c4e2d56b2528836d45130d251308ead05009a3d4fee15000000"
)


def fixture_store(root: Path) -> None:
    """Build the fixture store.

    It has every kind of record, two months, all three stores, and failed attempts.
    """
    layout = files.layout(root)
    encoded = [
        ("Content-Type", "application/json"),
        ("Content-Encoding", "gzip"),
        ("ETag", '"v1"'),
    ]
    throttled = replace(
        fetched(LIST, b"slow down", NOW),
        status_line="HTTP/1.1 429 Too Many Requests",
        outcome=Outcome.THROTTLED,
    )
    silent = replace(
        fetched(LIST, b"", NOW),
        status_line=None,
        body=None,
        outcome=Outcome.TRANSPORT,
        detail="timed out",
    )
    with Writer(layout, "example", places.PUBLIC, COLLECTOR) as writer:
        first = writer.exchange(
            "prices", fetched(LIST, PACKED, OCTOBER, encoded), OCTOBER, OCTOBER
        )
        writer.exchange(
            "prices",
            fetched(LIST, PACKED, OCTOBER, encoded),
            OCTOBER + DAY,
            OCTOBER + DAY,
        )
        writer.exchange(
            "prices", fetched(LIST, b'{"prices": []}', NOW - DAY), NOW - DAY, NOW - DAY
        )
        writer.exchange("prices", throttled, NOW, NOW)
        writer.exchange("prices", silent, NOW + DAY, NOW + DAY)
        writer.conversion(
            "prices-unpacked",
            "urn:riffle:example:prices-unpacked",
            b'{"prices": [1, 2, 3]}',
            Stamp(OCTOBER, "fetched"),
            NOW,
            "unpacked from the gzip kept beside it",
            "application/json",
            first.capture.record if first.capture else "",
        )
    with Writer(layout, "example", places.PRIVATE, COLLECTOR) as writer:
        writer.exchange(
            "stock", fetched(LIST + "/stock", b"id,count\n1,4\n", NOW), NOW, NOW
        )
    with Writer(layout, "manabox", places.OWNER, OWNER) as writer:
        writer.resource(
            "collection",
            "urn:riffle:manabox:collection",
            b"Name,Quantity\nIsland,4\n",
            Stamp(NOW - DAY, "the file's modified time"),
            NOW,
            "text/csv",
            "handed over as collection.csv",
        )
    # The locks are a run's, not the store's.
    shutil.rmtree(layout.root / "state")


if __name__ == "__main__":
    shutil.rmtree(FIXTURE, ignore_errors=True)
    fixture_store(FIXTURE)
