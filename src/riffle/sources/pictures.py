"""The pictures a source serves, how hard they may be asked, and what a whole one is.

A source that serves pictures says so in its definition's ``[options.pictures]``: the
hosts they come from and the pace at which they may be asked, which is the source's to
state and is often slower than its data's. One request asks for one picture. The answer
is a picture when it is whole and its first bytes are those of a PNG, JPEG, WebP, or GIF
file, whatever the server calls it.
"""

from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime, timedelta
from enum import StrEnum

from riffle.common import times
from riffle.sources.definition import BadDefinition, Definition
from riffle.sources.http import Client
from riffle.sources.pace import Limits, not_before

KINDS = (
    (b"\x89PNG\r\n\x1a\n", "png"),
    (b"\xff\xd8\xff", "jpg"),
    (b"GIF87a", "gif"),
    (b"GIF89a", "gif"),
)


def kind(body: bytes) -> str:
    """Return the kind of picture a body is, by its first bytes; "" when it is none."""
    if body[:4] == b"RIFF" and body[8:12] == b"WEBP":
        return "webp"
    return next((name for start, name in KINDS if body.startswith(start)), "")


@dataclass(frozen=True)
class Served:
    """What a source says of the pictures it serves."""

    source: str
    hosts: tuple[str, ...]
    limits: Limits
    max_bytes: int
    held: str = ""
    """Why no picture of the source may be asked yet; its definition's own hold."""


def served(definition: Definition) -> Served | None:
    """Return what a source's definition says of its pictures; None when it serves none.

    Raises:
        BadDefinition: The pictures' table lacks a host or a pace.
    """
    table = definition.options.get("pictures")
    if table is None:
        return None
    try:
        limits = Limits(
            requests=int(table["requests"]),
            window=timedelta(seconds=table["window_seconds"]),
            gap=timedelta(seconds=table.get("gap_seconds", 0)),
        )
        hosts = tuple(table["hosts"])
        return Served(
            definition.name, hosts, limits, int(table["max_bytes"]), definition.held
        )
    except KeyError as e:
        raise BadDefinition(
            f"{definition.name}'s pictures have no {e.args[0]}"
        ) from None


class Outcome(StrEnum):
    """What one request for a picture came to."""

    PICTURE = "picture"
    MISSING = "missing"
    THROTTLED = "throttled"
    FAILED = "failed"


@dataclass(frozen=True)
class Answer:
    """One picture asked for: what came of it, and its bytes and kind when it came."""

    outcome: Outcome
    body: bytes = b""
    kind: str = ""
    detail: str = ""
    not_before: datetime | None = None


class Pictures:
    """Asks one source for its pictures, one request each, through one client."""

    def __init__(
        self, served: Served, client: Client, clock: Callable[[], datetime] = times.now
    ) -> None:
        """Set up asking a source's pictures through a client, with the given clock."""
        self.served = served
        self.client = client
        self.clock = clock

    def fetch(self, url: str) -> Answer:
        """Ask for one picture and say what came."""
        exchange = self.client.ask(
            url, accept="image/*", max_bytes=self.served.max_bytes
        )
        status = exchange.status
        if exchange.refused or exchange.error:
            return Answer(Outcome.FAILED, detail=exchange.refused or exchange.error)
        if status in (429, 503):
            later = not_before(exchange.header("Retry-After"), self.clock())
            return Answer(
                Outcome.THROTTLED, detail=f"answered {status}", not_before=later
            )
        if status in (404, 410):
            return Answer(Outcome.MISSING, detail=f"answered {status}")
        if status != 200 or exchange.body is None:
            return Answer(Outcome.FAILED, detail=f"answered {exchange.status_line}")
        if exchange.cut:
            return Answer(Outcome.FAILED, detail=exchange.cut)
        found = kind(exchange.body)
        if not found:
            return Answer(Outcome.FAILED, detail="the answer is not a picture")
        return Answer(Outcome.PICTURE, exchange.body, found)
