"""Keeping another collector's recorded exchanges as captures.

While an earlier collector still does the fetching, a recorder beside it keeps every
exchange it has: the request, the status line, the headers, and the body as served. Read
in here, each becomes what the collect loop would have written had it made the exchange
itself: an attempt line always, and a capture when the answer is one that keeps. The
source's own provider says which feed an address belongs to and reads the answer, so a
page without what it should hold is not kept as if it were whole. Nothing is asked of
the source, and the source's collector state is left alone.

A body is kept only if it is the body the recorder says it wrote, by size and SHA-256.
Reading the same exchanges in again writes nothing.
"""

from collections.abc import Callable, Iterable, Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from typing import Protocol, cast

import riffle.sources as sources
from riffle.captures.reading import View
from riffle.captures.writing import RECORDER, Writer
from riffle.common import files, hashing
from riffle.sources import outcomes
from riffle.sources.contract import Feed, Fetched, Provider, QueueProvider, Request
from riffle.sources.definition import Definition
from riffle.sources.http import Client, Exchange
from riffle.sources.state import State

UNNAMED = "unnamed/"
"""The feed prefix of an address that is no feed of its source: kept, and told apart."""
ASKS_NOTHING = "recorded exchanges are read in, and nothing is asked"


class Recorded(Protocol):
    """One exchange as a recorder kept it; nothing here is written to."""

    @property
    def at(self) -> datetime:
        """Return when the request was sent."""

    @property
    def method(self) -> str:
        """Return the request's method."""

    @property
    def asked(self) -> str:
        """Return the address the request asked for."""

    @property
    def sent(self) -> Sequence[tuple[str, str]]:
        """Return the request's headers, in the order sent."""

    @property
    def url(self) -> str:
        """Return the address the answer came from."""

    @property
    def status(self) -> int:
        """Return the answer's status code."""

    @property
    def reason(self) -> str:
        """Return the answer's reason phrase."""

    @property
    def version(self) -> str | None:
        """Return the answer's HTTP version, where the recorder kept it."""

    @property
    def headers(self) -> Sequence[tuple[str, str]]:
        """Return the answer's headers, in the order received."""

    @property
    def body(self) -> Path:
        """Return the file that holds the answer's body as it came."""

    @property
    def size(self) -> int:
        """Return the body's size in bytes, as the recorder wrote it down."""

    @property
    def sha256(self) -> str:
        """Return the body's SHA-256, as the recorder wrote it down."""

    @property
    def whole(self) -> bool:
        """Return whether the recorder kept the whole body."""


class _Reads(Protocol):
    def named(self, url: str) -> Feed | None: ...
    def served(self, feed: Feed, exchange: Exchange) -> Fetched: ...


@dataclass
class Ingested:
    """What reading recorded exchanges in came to."""

    source: str
    read: int = 0
    kept: int = 0
    """Captures written now."""
    attempts: int = 0
    """Attempt lines written now; the rest of what was read had been read in before."""
    outcomes: dict[str, int] = field(default_factory=dict)
    unnamed: list[str] = field(default_factory=list)
    """Addresses that are no feed of the source, each kept under a feed made from it."""
    refused: list[str] = field(default_factory=list)
    """Bodies other than what the recorder says it wrote; nothing of theirs is kept."""


def _exchange(recorded: Recorded, body: bytes) -> Exchange:
    return Exchange(
        Request(recorded.method, recorded.asked, tuple(recorded.sent)),
        f"{recorded.version or 'HTTP/1.1'} {recorded.status} "
        f"{recorded.reason}".rstrip(),
        tuple(recorded.headers),
        body,
        cut=""
        if recorded.whole
        else "the recorded body stops short of the whole answer",
    )


@contextmanager
def asking_nothing(
    definition: Definition, view: View, clock: Callable[[], datetime]
) -> Iterator[Provider | QueueProvider]:
    """Build a source's provider over a client that refuses every request.

    The provider reads and never asks.
    """
    client = Client(definition.hosts, permit=lambda url: ASKS_NOTHING)
    try:
        yield sources.provider(definition, client, State(), view, clock)
    finally:
        client.close()


@contextmanager
def replaying(
    definition: Definition, capturer: str, root: Path | None = None
) -> Iterator[tuple[Writer, _Reads, list[datetime]]]:
    """Open a source's store to keep exchanges another had with it, each at most once.

    Yields:
        The writer, the source's provider, and the times the provider's clock reads: it
        tells the last one, so the caller adds each exchange's own time before settling
        it.
    """
    now: list[datetime] = []
    with Writer(
        files.layout(root), definition.name, definition.store, capturer, replay=True
    ) as writer:
        view = View(writer.store, writer.index, writer.layout.root)
        with asking_nothing(definition, view, lambda: now[-1]) as provider:
            yield writer, cast(_Reads, provider), now


def unread(exchange: Exchange, feed: Feed, at: datetime) -> Fetched:
    """Settle an exchange for a feed its source does not list.

    No reader knows how to read it.
    """
    return outcomes.settle(exchange, feed, at, lambda answered: outcomes.Reading())


def ingest(
    definition: Definition, recorded: Iterable[Recorded], *, root: Path | None = None
) -> Ingested:
    """Read one source's recorded exchanges into its store, each at most once.

    Args:
        definition: The source, as its definition describes it.
        recorded: The exchanges, in the order their answers came.
        root: The data directory; the one in use when not given.

    Raises:
        Locked: Another run is writing this source.
    """
    done = Ingested(definition.name)
    with replaying(definition, RECORDER, root) as (writer, provider, now):
        for one in recorded:
            done.read += 1
            name = f"{one.body.parent.name}/{one.body.stem}"
            body = one.body.read_bytes()
            if (len(body), hashing.sha256(body)) != (one.size, one.sha256):
                done.refused.append(
                    f"{name}: the body is not the {one.size:,} bytes the recorder wrote"
                )
            else:
                now.append(one.at)
                exchange = _exchange(one, body)
                feed = provider.named(one.asked)
                if feed is None:
                    feed = Feed(UNNAMED + one.asked.partition("://")[2], one.asked)
                    done.unnamed.append(one.asked)
                    fetched = unread(exchange, feed, one.at)
                else:
                    fetched = provider.served(feed, exchange)
                said = [
                    f"read in from the earlier collector's recorded exchange {name}"
                ]
                if one.url != one.asked:
                    said.append(f"answered from {one.url}")
                if fetched.detail:
                    said.append(fetched.detail)
                written = writer.exchange(
                    feed.name, fetched, one.at, one.at, detail="; ".join(said)
                )
                if written.fresh:
                    done.attempts += 1
                    done.kept += written.capture is not None
                    outcome = written.attempt.outcome
                    done.outcomes[outcome] = done.outcomes.get(outcome, 0) + 1
    return done
