"""Every exchange a collector has with its source, kept as it was served.

While `recording` is open for a source, each answer riffle.net gets is kept: the
request, the answer's status line and headers, and its body byte for byte as received,
before any content decoding, so a body served gzipped is kept gzipped. An error's answer
is kept like any other.

    <folder>/<source>/<day>/<time>-<n>.body  the body
    <folder>/<source>/<day>/<time>-<n>.json  the request, the status line, the headers,
                                             and the body's size and SHA-256

<day> and <time> say when the answer came, in UTC; <n> tells apart answers of the same
microsecond. The body is written as it arrives and the .json when it ends, so a body
with no .json beside it was cut off with its run. A body marked not whole stops short of
what the source had to send: the collector hung up on a list it already keeps, or the
answer broke off.

Three things are the HTTP library's and aren't kept as sent. A chunked body is kept
joined, under headers that still say chunked. The headers the library adds to a request
(Connection, and Accept-Encoding: identity where the collector names none) aren't
listed. Of a redirect followed within its origin (riffle.net) only the last answer is
seen, with the address it came from; one to another host isn't followed, and is kept as
the answer it is.

A folder that can't be written loses the exchange, never the collector's fetch: what was
lost is listed in the recording for whoever opened it to report.
"""

import hashlib
import json
from collections.abc import Iterator
from contextlib import contextmanager, suppress
from contextvars import ContextVar
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import IO, Any
from urllib.request import Request

from riffle import files, times

VERSIONS = {10: "HTTP/1.0", 11: "HTTP/1.1"}


@dataclass(frozen=True)
class Recording:
    """Where one source's exchanges go, and what couldn't be kept there."""

    folder: Path
    lost: list[str]


_recording: ContextVar[Recording | None] = ContextVar("recording", default=None)


@contextmanager
def recording(folder: Path | None, source: str) -> Iterator[list[str]]:
    """Keep every exchange in the block under source in folder; none without a folder.

    Yields:
        What couldn't be kept, a line each, filled in as the block runs.
    """
    lost: list[str] = []
    if folder is None:
        yield lost
        return
    token = _recording.set(Recording(folder / source, lost))
    try:
        yield lost
    finally:
        _recording.reset(token)


def _claim(day: Path, at: datetime) -> IO[bytes]:
    """A new body file named for at, the first of its names not taken."""
    day.mkdir(parents=True, exist_ok=True)
    n = 0
    while True:
        try:
            return (day / f"{at:%H%M%S.%f}Z-{n}.body").open("xb")
        except FileExistsError:
            n += 1


class Kept:
    """One exchange being kept: its body as it arrives, its record when it ends."""

    def __init__(self, into: Recording, request: Request, answer: Any) -> None:
        """Start keeping the new answer to request in a body file of its own."""
        at = times.now()
        self._lost = into.lost
        self._sha256, self._size = hashlib.sha256(), 0
        self._record = {
            "at": at.isoformat(),
            "request": {
                "method": request.get_method(),
                "url": request.full_url,
                "headers": request.header_items(),
            },
            "url": answer.geturl(),
            "status": answer.status,
            "reason": answer.reason,
            "version": VERSIONS.get(getattr(answer, "version", 0)),
            "headers": list(answer.headers.items()),
        }
        self._body: IO[bytes] | None = _claim(into.folder / f"{at:%Y-%m-%d}", at)
        self.path = Path(self._body.name)

    def _lose(self, body: IO[bytes], e: OSError) -> None:
        self._lost.append(f"{self.path.name}: {e}")
        self._body = None
        with suppress(OSError):
            body.close()

    def write(self, chunk: bytes) -> None:
        """Keep the body's next piece as received."""
        if self._body is not None:
            self._sha256.update(chunk)
            self._size += len(chunk)
            try:
                self._body.write(chunk)
            except OSError as e:
                self._lose(self._body, e)

    def end(self, whole: bool) -> None:
        """Close the body and write the record. whole: the body was read to its end."""
        if self._body is not None:
            body = {
                "file": self.path.name,
                "size": self._size,
                "sha256": self._sha256.hexdigest(),
                "whole": whole,
            }
            try:
                self._body.close()
                with files.replacing(self.path.with_suffix(".json")) as part:
                    part.write_text(
                        json.dumps(self._record | {"body": body}, indent=1) + "\n",
                        "utf-8",
                    )
            except OSError as e:
                self._lose(self._body, e)
            self._body = None


def keep(request: Request, answer: Any) -> Kept | None:
    """Start keeping the exchange whose answer just came; None when none is recorded."""
    into = _recording.get()
    if into is None:
        return None
    try:
        return Kept(into, request, answer)
    except OSError as e:
        into.lost.append(f"{request.full_url}: {e}")
        return None


@dataclass(frozen=True)
class Exchange:
    """A kept exchange, read back."""

    at: datetime
    method: str
    asked: str
    sent: list[tuple[str, str]]
    url: str
    status: int
    reason: str
    version: str | None
    headers: list[tuple[str, str]]
    body: Path
    size: int
    sha256: str
    whole: bool


def _pairs(headers: list[list[str]]) -> list[tuple[str, str]]:
    return [(name, value) for name, value in headers]


def _order(path: Path) -> tuple[str, str, int]:
    at, _v, n = path.stem.rpartition("-")
    return path.parent.name, at, int(n)


def read(folder: Path) -> Iterator[Exchange]:
    """A source's kept exchanges from its folder, in the order their answers came."""
    for path in sorted(folder.glob("*/*.json"), key=_order):
        kept = json.loads(path.read_text(encoding="utf-8"))
        request, body = kept["request"], kept["body"]
        yield Exchange(
            at=datetime.fromisoformat(kept["at"]),
            method=request["method"],
            asked=request["url"],
            sent=_pairs(request["headers"]),
            url=kept["url"],
            status=kept["status"],
            reason=kept["reason"],
            version=kept["version"],
            headers=_pairs(kept["headers"]),
            body=path.with_name(body["file"]),
            size=body["size"],
            sha256=body["sha256"],
            whole=body["whole"],
        )
