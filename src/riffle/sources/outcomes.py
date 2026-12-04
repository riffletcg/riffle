"""Turn one exchange into the one outcome it came to, the same way for every source.

The status decides first. No response is ``transport``. A 304 is ``not_modified``. A 429,
any answer with a Retry-After, and any status the source uses to say "slow down" are
``throttled``. A 5xx is ``transport``: the server failed to give an answer, and the pace
backs off. A status by which the source says it has nothing under that name is ``empty``.
Any other status that is not a success, a redirect included, is ``partial``, and names
itself: it is never retried at once and never followed.

A success is then read by the source's own reader, which says what is missing, or that the
answer holds nothing, and gives the source's stamp. A body cut short is ``partial``; one
whose bytes are the last capture's is ``unchanged``; anything else is ``list``.
"""

from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime

from riffle.common import hashing, times
from riffle.sources import pace
from riffle.sources.contract import Feed, Fetched, Outcome, Stamp
from riffle.sources.http import Exchange


@dataclass(frozen=True)
class Reading:
    """What a source's reader makes of a successful answer."""

    stamp: Stamp | None = None
    empty: str = ""
    """What the answer lacks to hold anything, such as "no rows"; empty when it holds something."""
    missing: str = ""
    """What is missing from a whole answer; empty when it is whole."""
    note: str = ""
    """Something a person should know about an answer that is kept all the same."""


Reader = Callable[[Exchange], Reading]


def header_stamp(exchange: Exchange, now: datetime) -> Stamp:
    """Return the stamp an answer's Last-Modified gives, else the fetch time, saying which."""
    modified = times.http_date(exchange.header("Last-Modified"))
    return Stamp(now, "fetched") if modified is None else Stamp(modified, "last-modified")


def settle(
    exchange: Exchange,
    feed: Feed,
    now: datetime,
    read: Reader,
    last_sha256: str | None = None,
    throttles: tuple[int, ...] = (),
) -> Fetched:
    """Return the exchange as ``Fetched``, with its outcome, stamp, and not-before time.

    Args:
        exchange: What the client handed back.
        feed: The feed that was asked, for its ``absent`` statuses.
        now: When the fetch was made, in UTC.
        read: The source's reader for a successful answer.
        last_sha256: The SHA-256 of the feed's last capture, if it has one.
        throttles: Further statuses by which this source asks for a pause.
    """

    def came(outcome: Outcome, detail: str = "", stamp: Stamp | None = None) -> Fetched:
        wait = pace.not_before(exchange.header("Retry-After"), now) if outcome is Outcome.THROTTLED else None
        return Fetched(
            request=exchange.request,
            status_line=exchange.status_line,
            headers=exchange.headers,
            body=exchange.body,
            stamp=stamp or header_stamp(exchange, now),
            outcome=outcome,
            not_before=wait,
            detail=detail,
        )

    status = exchange.status
    if exchange.refused:
        return came(Outcome.PARTIAL, f"not asked: {exchange.refused}")
    if status is None:
        return came(Outcome.TRANSPORT, exchange.error or "no answer")
    said = f"HTTP {status}"
    if status == 304:
        return came(Outcome.NOT_MODIFIED)
    if status == 429 or status in throttles or exchange.header("Retry-After") is not None:
        return came(Outcome.THROTTLED, said)
    if status >= 500:
        return came(Outcome.TRANSPORT, said)
    if status in feed.absent:
        return came(Outcome.EMPTY, f"{said}: the source has nothing under this name")
    if not 200 <= status < 300:
        where = exchange.header("Location")
        return came(Outcome.PARTIAL, f"{said} to {where}, not followed" if where else said)
    if exchange.cut:
        return came(Outcome.PARTIAL, exchange.cut)
    reading = read(exchange)
    if reading.missing:
        return came(Outcome.PARTIAL, reading.missing, reading.stamp)
    if reading.empty:
        return came(Outcome.EMPTY, reading.empty, reading.stamp)
    same = last_sha256 is not None and hashing.sha256(exchange.body or b"") == last_sha256
    return came(Outcome.UNCHANGED if same else Outcome.LIST, reading.note, reading.stamp)
