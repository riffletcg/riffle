"""HTTP for every outside source: Scryfall, mtgo.com, tcgcsv.com, MTGJSON, GoatBots,
Cardmarket, Card Kingdom, Mana Pool.

Every request sends a descriptive User-Agent, as the first three ask.
Scryfall also says a 429 must never be ignored or powered through, so
rate-limit answers wait — for Retry-After when the server sends one, as
seconds or as an HTTP date — before the next try. A wait longer than PATIENCE
isn't slept through: the fetch fails, naming the time the source gave, and
that time is kept in <data_dir>/not-before/<host>, so no fetch asks the host
anything until it's past, in this run or a later one. get_once, whose caller
keeps its own pauses, neither writes nor reads it. A 404 is an answer, not a
failure: callers get None and decide what "missing" means. A download can name
other statuses that mean missing (Cardmarket's server answers 403 for a file
it doesn't have).

Every fetch is bounded in time and in size. timeout is the longest wait for
the source to say anything, and once its answer starts the body has that long
plus a second for every SLOWEST bytes received, so an answer that trickles in
is given up on. limit is the most bytes a body may be, as received and, for
fetch_new, as unpacked: HELD for an answer read into memory, KEPT for one
streamed to a file. An answer past a bound is a FetchError, and a download
leaves nothing behind.

Downloads stream to <dest>.part and are renamed into place only when
complete, so an interrupted run never leaves a truncated file. An answer cut
off partway is a FetchError like any other failure: a connection dropped or
timed out mid-read, a chunked answer that ends early (http.client's
IncompleteRead, which isn't an OSError), or a download that ends short of its
Content-Length (http.client just stops reading there). A host that gives no
answer at all, try after try, is a NoAnswer, so a source asking it for many
files can stop there instead of waiting out each one.

fetch_new asks for a list that may be one already kept, with one request: it sends the
last ETag, so a source that keeps them answers 304 and nothing more, asks for gzip, and
hangs up once the list's first bytes show it's kept. What it found carries the answer's ETag
and Last-Modified.

While a collector's exchanges are recorded (riffle.exchanges), each answer is kept as it was
served: its status line, its headers, and its body before any unpacking. An error's body,
which no caller reads, is read then for the record.
"""

import http.client
import socket
import time
import urllib.error
import urllib.request
import zlib
from collections.abc import Callable, Collection
from contextlib import suppress
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from email.utils import parsedate_to_datetime
from pathlib import Path
from typing import IO, Any
from urllib.parse import urlsplit

from riffle import __version__, exchanges, files, times
from riffle.config import data_dir

USER_AGENT = f"riffle/{__version__} (github.com/keltzbm/riffle)"
RETRY_STATUS = {429, 500, 502, 503, 504}
CHUNK = 1 << 20
HEAD = 4096  # bytes of a list fetch_new reads before deciding whether it's kept
# Bytes a second a body must average once its fetch's timeout is spent. A stalled answer already
# times out; this ends one that never stalls and never finishes.
SLOWEST = 16 << 10
# The most bytes of an answer read into memory: a page, an index, one set's prices. Far more than
# any is, so it stops only an answer that has gone wrong.
HELD = 256 << 20
# The most bytes of a file streamed to disk, set as far above the largest a source serves.
KEPT = 16 << 30
# Seconds: the longest wait a source may ask for before the next try.
PATIENCE = 300.0

Progress = Callable[[int, int | None], None]  # (bytes so far, total bytes if known)


class FetchError(RuntimeError):
    """A source didn't answer, or answered with an error that retrying won't fix."""


class NoAnswer(FetchError):
    """No answer at all, however many tries: the host is down or unreachable, so a source's
    other requests won't do better this run."""


def _why(e: BaseException) -> str:
    return str(e) or type(e).__name__


def retry_after(value: str | None, now: datetime) -> timedelta | None:
    """How long a Retry-After header asks for: seconds, or an HTTP date. None when there's
    none, or it's neither."""
    if value is None:
        return None
    try:
        return timedelta(seconds=float(value))
    except (ValueError, OverflowError):
        pass
    try:
        when = parsedate_to_datetime(value)
    except (TypeError, ValueError, IndexError):
        return None
    return when - now if when.tzinfo is not None else None


def not_before_path(url: str) -> Path:
    """Where the time a host asked to be left alone until is kept, a file a host."""
    return data_dir() / "not-before" / (urlsplit(url).hostname or "unnamed")


def _left_alone(url: str) -> None:
    """A FetchError while the wait a host asked for still runs; the file goes once it's over."""
    path = not_before_path(url)
    try:
        until = datetime.fromisoformat(path.read_text(encoding="utf-8").strip())
        waiting = times.now() < until
    except (OSError, ValueError, TypeError):
        return
    if waiting:
        raise FetchError(f"not asked: {path.name} asked to wait until {times.utc(until)}")
    path.unlink(missing_ok=True)


def _wait(url: str, answer: "_Answer", backoff: float) -> float:
    """Seconds to wait before asking again: as long as Retry-After asks, else the backoff, as
    for a wait that's over already. One longer than PATIENCE is a FetchError, and the time it
    ends is kept (not_before_path) for the fetches and the runs after this one."""
    now = times.now()
    asked = retry_after(answer.headers.get("Retry-After") if answer.headers else None, now)
    if asked is None or asked <= timedelta(0):
        return backoff
    if asked.total_seconds() <= PATIENCE:
        return asked.total_seconds()
    try:
        until = now + asked
    except OverflowError:
        until = datetime.max.replace(tzinfo=UTC)
    with suppress(OSError), files.replacing(not_before_path(url)) as part:
        part.write_text(until.isoformat(timespec="seconds") + "\n", encoding="utf-8")
    raise FetchError(f"HTTP {answer.status}, and asked to wait until {times.utc(until)}")


class _Answer:
    """An answer read inside its fetch's bounds (SLOWEST from when it started, and limit bytes),
    each piece kept as received while the collector's exchanges are recorded. error marks a
    status urlopen raises for: its body is read only for that record."""

    def __init__(self, r: Any, error: bool, timeout: float, limit: int) -> None:
        self.r, self.error, self.timeout, self.limit = r, error, timeout, limit
        self.started = time.monotonic()
        self.headers = r.headers
        length = self.headers.get("Content-Length") if self.headers else None
        self.total = int(length) if length and length.isdigit() else None
        self.received = 0
        self.ended = False
        self.kept: exchanges.Kept | None = None

    @property
    def status(self) -> int:
        return self.r.status

    @property
    def whole(self) -> bool:
        """Whether all of the body came: its Content-Length where it has one, else to its end."""
        return self.ended if self.total is None else self.received == self.total

    def read(self, size: int | None = None) -> bytes:
        """The body's next bytes as they arrive, size (or CHUNK) at most; none at its end."""
        if self.total is not None and self.total > self.limit:
            raise FetchError(f"an answer of {self.total:,} bytes, over the {self.limit:,} a fetch takes")
        chunk = self.r.read1(size or CHUNK)
        if not chunk:
            self.ended = True
            return chunk
        self.received += len(chunk)
        if self.kept is not None:
            self.kept.write(chunk)
        if self.received > self.limit:
            raise FetchError(f"an answer over the {self.limit:,} bytes a fetch takes")
        took = time.monotonic() - self.started
        if took > self.timeout + self.received / SLOWEST:
            raise FetchError(f"too slow: {self.received:,} bytes in {took:,.0f} seconds")
        return chunk

    def body(self) -> bytes:
        """The whole body; one cut short of its Content-Length is a FetchError."""
        body = b"".join(iter(self.read, b""))
        if not self.whole:
            raise FetchError(f"answer cut off after {self.received:,} of {self.total:,} bytes")
        return body

    def close(self) -> None:
        self.r.close()
        if self.kept is not None:
            self.kept.end(self.whole)

    def drop(self) -> None:
        """Close an answer whose body nobody reads, read first when it's being kept."""
        if self.kept is not None:
            with suppress(FetchError, OSError, http.client.HTTPException):
                while self.read():
                    pass
        self.close()

    def __enter__(self) -> "_Answer":
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()


def _ask(req: urllib.request.Request, timeout: float, limit: int) -> _Answer:
    """One request. Any status is an answer; no answer at all raises as urlopen does."""
    try:
        r, error = urllib.request.urlopen(req, timeout=timeout), False
    except urllib.error.HTTPError as e:
        r, error = e, True
    answer = _Answer(r, error, timeout, limit)
    answer.kept = exchanges.keep(req, r)
    return answer


def _open(
    url: str,
    accept: str,
    timeout: float,
    retries: int,
    limit: int,
    missing: Collection[int] = (404,),
    headers: dict[str, str] | None = None,
    answers: Collection[int] = (),
) -> _Answer | None:
    """An open answer, or None for a status in missing. A status in answers is returned as
    the answer it is (a 304). Retries stalls, rate limits, and 5xx. Asks nothing of a host
    whose long wait still runs."""
    _left_alone(url)
    sent = {"User-Agent": USER_AGENT, "Accept": accept, **(headers or {})}
    req = urllib.request.Request(url, headers=sent)
    for attempt in range(retries + 1):
        backoff = 2.0 * (attempt + 1)
        try:
            answer = _ask(req, timeout, limit)
        except (OSError, http.client.HTTPException) as e:  # timeouts, refusals, resets, a garbled answer
            if attempt == retries:
                raise NoAnswer(
                    f"no answer after {retries + 1} tries ({getattr(e, 'reason', None) or _why(e)})"
                ) from e
            wait = backoff
        else:
            if not answer.error:
                return answer
            if answer.status in missing:
                answer.drop()
                return None
            if answer.status in answers:
                return answer
            answer.drop()
            if answer.status not in RETRY_STATUS or attempt == retries:
                raise FetchError(f"HTTP {answer.status}") from answer.r
            wait = _wait(url, answer, backoff)
        time.sleep(wait)
    raise AssertionError("unreachable")


def wait_online(*hosts: str, timeout: float = 120.0, pause: float = 5.0, port: int = 443) -> float | None:
    """Seconds until any of hosts accepted a connection, tried in order, or None if none did
    within timeout. A job launchd runs as the Mac wakes starts before the network is back.
    One host that's down, or whose name won't resolve, doesn't make the network look down."""
    start = time.monotonic()
    while True:
        for host in hosts:
            try:
                with socket.create_connection((host, port), timeout=pause):
                    return time.monotonic() - start
            except OSError:
                pass
        if time.monotonic() - start + pause > timeout:
            return None
        time.sleep(pause)


@dataclass
class Reply:
    body: bytes
    headers: dict[str, str]  # names lower-cased: "last-modified"


def get_reply(
    url: str, accept: str = "*/*", timeout: float = 60, retries: int = 2, limit: int = HELD
) -> Reply | None:
    """The whole body and the answer's headers, or None for 404."""
    answer = _open(url, accept, timeout, retries, limit)
    if answer is None:
        return None
    with answer:
        try:
            body = answer.body()
        except (OSError, http.client.HTTPException) as e:
            raise FetchError(f"answer broke off while reading ({_why(e)})") from e
        return Reply(body, {name.lower(): value for name, value in answer.headers.items()})


def get(
    url: str, accept: str = "*/*", timeout: float = 60, retries: int = 2, limit: int = HELD
) -> bytes | None:
    """The whole body, or None for 404."""
    reply = get_reply(url, accept, timeout, retries, limit)
    return None if reply is None else reply.body


@dataclass
class Answer:
    status: int
    url: str  # where the answer came from: not the URL asked for after a redirect
    body: bytes
    retry_after: str | None = None  # the Retry-After header, as sent


def get_once(url: str, accept: str = "*/*", timeout: float = 60, limit: int = HELD) -> Answer:
    """One request and no retries, so each attempt is one request its caller can log.
    Any HTTP status is an answer; only no answer at all is a FetchError."""
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": accept})
    try:
        answer = _ask(req, timeout, limit)
        asked = answer.headers.get("Retry-After") if answer.headers else None
        if answer.error:
            answer.drop()
            return Answer(answer.status, answer.r.geturl() or url, b"", asked)
        with answer:
            return Answer(answer.status, answer.r.geturl(), answer.body(), asked)
    except (OSError, http.client.HTTPException) as e:
        raise FetchError(_why(e)) from e


def download(
    url: str,
    dest: Path,
    accept: str = "*/*",
    timeout: float = 60,
    retries: int = 2,
    progress: Progress | None = None,
    missing: Collection[int] = (404,),
    limit: int = KEPT,
) -> int | None:
    """Stream to dest, reporting progress per chunk. Bytes written, or None for a status in
    missing, 404 unless the caller says otherwise."""
    answer = _open(url, accept, timeout, retries, limit, missing)
    if answer is None:
        return None
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_name(dest.name + ".part")
    total = answer.total
    done = 0
    try:
        with answer, tmp.open("wb") as f:
            while chunk := answer.read():
                f.write(chunk)
                done += len(chunk)
                if progress:
                    progress(done, total)
    except (
        OSError,
        http.client.HTTPException,
    ) as e:  # timeouts, dropped connections, a cut-off chunked answer
        tmp.unlink(missing_ok=True)
        raise FetchError(f"download interrupted after {done:,} bytes ({_why(e)})") from e
    except BaseException:
        # Ctrl-C, or an answer past a bound: leave nothing half-written behind.
        tmp.unlink(missing_ok=True)
        raise
    if total is not None and done != total:
        tmp.unlink(missing_ok=True)
        raise FetchError(f"download cut off after {done:,} of {total:,} bytes")
    tmp.replace(dest)
    return done


@dataclass
class Fetched:
    """What fetch_new found: "unchanged" (a 304 for the ETag sent), "known" (hung up once the
    list's first bytes showed it's kept) or "new" (written to dest whole, unpacked)."""

    status: str
    head: bytes  # the list's first bytes, unpacked; none when unchanged
    etag: str | None  # the answer's, or the one sent when unchanged
    size: int = 0  # bytes written
    modified: datetime | None = None  # the answer's Last-Modified (UTC); none when unchanged


def http_time(value: str | None) -> datetime | None:
    """An HTTP date (a Last-Modified), in UTC; None when there's none that can be read."""
    try:
        when = parsedate_to_datetime(value or "")
    except (TypeError, ValueError):
        return None
    return when.replace(tzinfo=when.tzinfo or UTC).astimezone(UTC)


def fetch_new(
    url: str,
    dest: Path,
    known: Callable[[bytes], bool],
    etag: str | None = None,
    accept: str = "*/*",
    timeout: float = 60,
    retries: int = 2,
    progress: Progress | None = None,
    missing: Collection[int] = (404,),
    limit: int = KEPT,
) -> Fetched | None:
    """One request for a list that may be one already kept; None for 404 (or missing). known gets the
    list's first HEAD bytes and says whether it's kept. A new list streams to dest as download
    does, gzip unpacked, and one cut off is a FetchError: short of its Content-Length, or a gzip
    stream that never ends. So is one that unpacks to more than limit."""
    headers = {"Accept-Encoding": "gzip"} | ({"If-None-Match": etag} if etag else {})
    answer = _open(url, accept, timeout, retries, limit, missing, headers, answers=(304,))
    if answer is None:
        return None
    if answer.status == 304:
        answer.drop()
        return Fetched("unchanged", b"", etag)
    said = answer.headers
    tag, modified = said.get("ETag"), http_time(said.get("Last-Modified"))
    unpack = zlib.decompressobj(31) if (said.get("Content-Encoding") or "").lower() == "gzip" else None
    written = 0
    tmp = dest.with_name(dest.name + ".part")

    def more(size: int) -> bytes | None:
        chunk = answer.read(size)
        if not chunk:
            return None
        return unpack.decompress(chunk) if unpack else chunk

    def wrote(f: IO[bytes], got: bytes) -> None:
        nonlocal written
        f.write(got)
        written += len(got)
        if written > limit:
            raise FetchError(f"a list that unpacks to over the {limit:,} bytes a fetch takes")
        if progress:
            progress(written, None)

    try:
        with answer:
            head = b""
            while len(head) < HEAD and (got := more(HEAD)) is not None:
                head += got
            if known(head[:HEAD]):
                return Fetched("known", head[:HEAD], tag, modified=modified)
            dest.parent.mkdir(parents=True, exist_ok=True)
            with tmp.open("wb") as f:
                wrote(f, head)
                while (got := more(CHUNK)) is not None:
                    wrote(f, got)
    except (OSError, http.client.HTTPException, zlib.error) as e:
        tmp.unlink(missing_ok=True)
        raise FetchError(f"download interrupted after {written:,} bytes ({_why(e)})") from e
    except BaseException:
        # Ctrl-C, or an answer past a bound: leave nothing half-written behind.
        tmp.unlink(missing_ok=True)
        raise
    if not answer.whole or (unpack is not None and not unpack.eof):
        tmp.unlink(missing_ok=True)
        raise FetchError(f"download cut off after {written:,} bytes")
    tmp.replace(dest)
    return Fetched("new", head[:HEAD], tag, written, modified)
