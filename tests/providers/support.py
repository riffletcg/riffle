"""What the source tests share: a made-up site and a made-up store.

They also share the outcomes every source has.

Nothing here reaches a network. A site is a table of answers by address, and every
answer comes as a stream, the way one from a real server does.
"""

import io
import zipfile
from collections.abc import Callable, Mapping
from datetime import UTC, datetime, timedelta
from typing import Any

import httpx

from riffle import curation
from riffle.common import hashing
from riffle.sources import Outcome, definition, provider
from riffle.sources.http import Client
from riffle.sources.state import State, Validator

NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)
Page = bytes | tuple | Exception | Callable[[httpx.Request], httpx.Response]


def zipped(files: dict[str, bytes]) -> bytes:
    """Build a zip archive that holds the files given, by name."""
    held = io.BytesIO()
    with zipfile.ZipFile(held, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, content in files.items():
            archive.writestr(name, content)
    return held.getvalue()


def served(status: int = 200, body: bytes = b"", headers: Any = ()) -> httpx.Response:
    """Build an answer whose body streams the bytes as a server would send them."""
    return httpx.Response(
        status, headers=list(dict(headers).items()), stream=httpx.ByteStream(body)
    )


class Site:
    """Answers by address, and every request that asked for one.

    An unknown address is a 404.
    """

    def __init__(self, pages: Mapping[str, Page] | None = None) -> None:
        self.pages = dict(pages or {})
        self.asked: list[httpx.Request] = []

    def __call__(self, request: httpx.Request) -> httpx.Response:
        self.asked.append(request)
        page = self.pages.get(str(request.url), (404,))
        if isinstance(page, Exception):
            raise page
        if isinstance(page, bytes):
            return served(200, page)
        return served(*page) if isinstance(page, tuple) else page(request)

    @property
    def urls(self) -> list[str]:
        return [str(request.url) for request in self.asked]


class Store:
    """What a store holds for one source, as a provider sees it."""

    def __init__(self) -> None:
        self.bodies: dict[str, bytes] = {}
        self.stamps: dict[str, list[datetime]] = {}
        self.asks: dict[str, datetime] = {}

    def keep(
        self,
        feed: str,
        body: bytes = b"",
        made: datetime = NOW,
        asked: datetime | None = None,
    ) -> "Store":
        self.bodies[feed] = body
        self.stamps.setdefault(feed, []).append(made)
        self.asks[feed] = asked or made
        return self

    def latest(self, feed: str) -> bytes | None:
        return self.bodies.get(feed)

    def made(self, feed: str) -> list[datetime]:
        return self.stamps.get(feed, [])

    def asked(self, feed: str) -> datetime | None:
        return self.asks.get(feed)


def defined(name: str) -> definition.Definition:
    """Read a source's real definition from the checkout's curation folder."""
    return definition.read(curation.sources()[name])


def build(
    name: str,
    site: Site,
    store: Store | None = None,
    state: State | None = None,
    now: datetime = NOW,
):
    """Build a source's provider over a made-up site."""
    described = defined(name)
    client = Client(
        described.hosts, transport=httpx.MockTransport(site), clock=lambda: now
    )
    return provider(described, client, state or State(), store or Store(), lambda: now)


def feed(source, name: str):
    """Return the feed of that name among those a source lists now."""
    return next(feed for feed in source.feeds() if feed.name == name)


def fetch(
    name: str,
    feed_name: str,
    page: Page,
    url: str | None = None,
    store: Store | None = None,
    now: datetime = NOW,
    site: Site | None = None,
):
    """Ask a source's feed once, over a site that serves the page.

    The page is at the feed's address, or the one given.
    """
    site = site if site is not None else Site()
    source = build(name, site, store, now=now)
    target = feed(source, feed_name)
    site.pages[url or target.url] = page
    return source.fetch(target)


SHARED = (
    "unchanged",
    "not modified",
    "throttled",
    "no answer",
    "server error",
    "redirect",
    "cut short",
)


def shared(
    case: str,
    name: str,
    pick: Callable[[Any], Any],
    whole: bytes,
    store: Store | None = None,
) -> None:
    """Check one of the outcomes every source shares, for one thing a source fetches.

    Args:
        case: One of ``SHARED``.
        name: The source.
        pick: Chooses what to fetch, a feed or an item, from the built provider.
        whole: A body the source would keep.
        store: What the store already holds, when the choice depends on it.
    """
    site, state = Site(), State()
    source = build(name, site, store, state)
    target = pick(source)
    key = target.name
    if case == "unchanged":
        site.pages[target.url] = whole
        state.digests[key] = hashing.sha256(whole)
        expected = Outcome.UNCHANGED
    elif case == "not modified":
        state.digests[key] = hashing.sha256(whole)
        state.etags[key] = Validator('"kept"', state.digests[key])
        site.pages[target.url] = lambda request: served(
            304 if request.headers.get("If-None-Match") == '"kept"' else 200
        )
        expected = Outcome.NOT_MODIFIED
    elif case == "throttled":
        site.pages[target.url] = (429, b"slow down", {"Retry-After": "120"})
        expected = Outcome.THROTTLED
    elif case == "no answer":
        site.pages[target.url] = httpx.ConnectTimeout("timed out")
        expected = Outcome.TRANSPORT
    elif case == "server error":
        site.pages[target.url] = (503, b"busy")
        expected = Outcome.TRANSPORT
    elif case == "redirect":
        site.pages[target.url] = (302, b"", {"Location": "https://elsewhere.example/"})
        expected = Outcome.PARTIAL
    else:
        site.pages[target.url] = (
            200,
            whole[: len(whole) // 2],
            {"Content-Length": str(len(whole))},
        )
        expected = Outcome.PARTIAL

    fetched = source.fetch(target)

    assert fetched.outcome is expected, fetched.detail
    assert site.urls == [target.url], (
        "one call is one request, to the address asked for and no other"
    )
    assert fetched.request.url == target.url
    if case == "throttled":
        assert fetched.not_before == NOW + timedelta(seconds=120)
    if case == "no answer":
        assert fetched.status_line is None
        assert fetched.detail == "timed out"
