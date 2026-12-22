"""What every source implements, and what it hands back.

A source has one of two shapes. A feed source publishes named feeds on a cadence: it
lists them, says cheaply whether a feed has something new, and fetches one. A queue
source discovers items from index pages and owes each until it is kept. Either way a
fetch hands back the whole exchange (the request as sent, the status line, the headers
as received, and the body as received, before any content decoding) with the one outcome
it came to. A feed source whose every reading is whole and replaces the one before
also lists, for each paged feed, the pages that make its reading, so the store keeps
only the newest whole one.

A provider never writes. Its state is handed to it, what the store already holds is read
through ``Known``, and whoever called it keeps what it returns.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import date, datetime
from enum import StrEnum
from typing import Protocol

Headers = tuple[tuple[str, str], ...]


class Outcome(StrEnum):
    """The seven things a fetch can come to."""

    LIST = "list"
    """New content."""
    EMPTY = "empty"
    """A valid answer with nothing in it."""
    UNCHANGED = "unchanged"
    """The same bytes as the feed's last capture."""
    NOT_MODIFIED = "not_modified"
    """The source said nothing changed, and sent no body."""
    THROTTLED = "throttled"
    """The source asked for a pause."""
    TRANSPORT = "transport"
    """No usable answer came: the connection failed, or the server did."""
    PARTIAL = "partial"
    """An answer came and is not the whole of what was asked for."""


KEEPS = frozenset({Outcome.LIST, Outcome.UNCHANGED})
"""The outcomes after which a capture is written."""
FAILURES = frozenset({Outcome.THROTTLED, Outcome.TRANSPORT, Outcome.PARTIAL})
"""The outcomes that count as a failed attempt."""


@dataclass(frozen=True)
class Request:
    """A request as it was sent."""

    method: str
    url: str
    headers: Headers


class Answered:
    """What an answer's status line and headers say.

    They are read the same way wherever an answer is held.
    """

    status_line: str | None
    headers: Headers

    @property
    def status(self) -> int | None:
        """Return the status code, or None when no response came."""
        return None if self.status_line is None else int(self.status_line.split()[1])

    def header(self, name: str) -> str | None:
        """Return the first header of that name, whatever its case."""
        wanted = name.lower()
        return next(
            (value for key, value in self.headers if key.lower() == wanted), None
        )


@dataclass(frozen=True)
class Stamp:
    """When the source made what it served, by its clock, and where that time was read.

    The basis is ``fetched`` when the source gave no time and the fetch time stands in.
    """

    at: datetime
    basis: str


@dataclass(frozen=True)
class Feed:
    """One named thing a feed source publishes."""

    name: str
    url: str
    accept: str = "*/*"
    max_bytes: int = 64 << 20
    needs: str | None = None
    """A feed that must be fetched earlier in the run, because this one reads it."""
    kind: str = ""
    """What a request for it counts as in the source's daily budget."""
    absent: tuple[int, ...] = (404,)
    """Statuses by which the source says it has nothing under this name."""


@dataclass(frozen=True)
class Item:
    """One thing a queue source owes until it is kept."""

    key: str
    url: str
    day: date
    """The item's own date, by the source's clock."""
    feed: str = ""
    """The feed its captures are kept under; its key when the source names none."""

    @property
    def name(self) -> str:
        """Return the feed the item's captures are kept under."""
        return self.feed or self.key


@dataclass(frozen=True)
class Check:
    """Whether a fetch is worth asking, and why."""

    new: bool
    why: str = ""
    stamp: Stamp | None = None
    fetched: "Fetched | None" = None
    """The exchange when checking cost a failed request, recorded like a fetch's."""


@dataclass(frozen=True)
class Fetched(Answered):
    """One whole exchange and what it came to."""

    request: Request
    status_line: str | None
    """None when no response came."""
    headers: Headers
    """As received, in order."""
    body: bytes | None
    """As received over HTTP/1.1, before content decoding."""
    stamp: Stamp
    outcome: Outcome
    not_before: datetime | None = None
    """When the source asked not to be asked before, from its Retry-After."""
    detail: str = ""
    """What is missing or what went wrong, for a person; empty when nothing did."""


@dataclass(frozen=True)
class Pages:
    """A paged feed as its kept pages name it."""

    feeds: tuple[str, ...]
    """Each page's feed, first to last; the first is the paged feed's own name."""
    ends: bool
    """Whether the last of them says no page follows it."""


@dataclass(frozen=True)
class Discovered:
    """What reading one index page found: the items it lists and the page's exchange."""

    items: tuple[Item, ...]
    fetched: Fetched
    feed: str
    """The feed the page's own captures are kept under."""


class Known(Protocol):
    """What the store already holds for a source, read and never written."""

    def latest(self, feed: str) -> bytes | None:
        """Return a feed's newest kept body, content-decoded; None if none is kept."""
        ...

    def made(self, feed: str) -> Sequence[datetime]:
        """Return the stamps of a feed's captures, oldest first."""
        ...

    def asked(self, feed: str) -> datetime | None:
        """Return when a feed was last asked and answered; None if it never was."""
        ...


class Provider(Protocol):
    """A feed source."""

    name: str

    def feeds(self) -> list[Feed]:
        """List the feeds known now, in the order to ask them.

        The list can grow during a run: a source whose feeds are named by an index lists
        more once that index is kept.
        """
        ...

    def check(self, feed: Feed) -> Check:
        """Say cheaply whether a feed has something new."""
        ...

    def fetch(self, feed: Feed) -> Fetched:
        """Ask for a feed with one request and hand back the whole exchange."""
        ...


class Rereads(Protocol):
    """A feed source each of whose whole readings replaces the one before."""

    def readings(self) -> list[Pages]:
        """List each paged feed as its kept pages name it now."""
        ...


class QueueProvider(Protocol):
    """A queue source."""

    name: str

    def discover(self) -> Discovered | None:
        """Read the one index page due, if any; the items it lists become owed."""
        ...

    def owed(self) -> list[Item]:
        """List the items still owed that are due a try, in the order to ask them."""
        ...

    def fetch(self, item: Item) -> Fetched:
        """Ask for one item with one request and hand back the whole exchange."""
        ...
