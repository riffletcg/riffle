"""HTTP for the earlier collectors.

They are Scryfall, mtgo.com, tcgcsv.com, MTGJSON, GoatBots, and the rest.

Every request sends a descriptive User-Agent, as the first three ask. A redirect within
its origin is followed, up to HOPS of them: the same host and port, or the same host
moving from http to https, never back. Any other redirect is not followed: it is an
answer like any other, so nothing is asked of a host nobody named. While ``counting`` is
open, every request sent is noted, each try, each hop, and each connection that failed
included, so a source's budget counts what really went out.

Scryfall says a 429 must never be ignored or powered through, so a throttle waits for
its Retry-After (seconds or an HTTP date, read by ``sources.pace.not_before``), or the
backoff when it names none, before the next try. A wait longer than PATIENCE isn't slept
through, and a throttle still there after the last try isn't tried again: either way the
fetch fails with ``Throttled``, and the time the host asked for (or PAUSE from now, when
it named none) is kept in <data_dir>/not-before/<host>. No fetch asks that host anything
until the time is past, in this run or a later one, and a kept time that can't be read
holds the host up until a person mends or removes it. get_once, whose caller keeps its
own pauses, neither writes nor reads it.

A 404 is an answer, not a failure: callers get None and decide what "missing" means. A
download can name other statuses that mean missing (Cardmarket's server answers 403 for
a file it doesn't have). Every other failure says what kind it is, as the platform's
sources name the outcome of an answer (``sources.outcomes.settle``): ``FetchError.kind``
and ``FetchError.status``. A certificate that fails its check is ``Untrusted`` and isn't
tried again.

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
hangs up once the list's first bytes show it's kept. A gzip answer is unpacked as it
comes, every member of it, a step at a time and never past its limit, and what it found
says so (``Fetched.unpacked``), so the bytes written are never taken for the bytes
served.

While a collector's exchanges are recorded (riffle.exchanges), each answer is kept as it
was served: its status line, its headers, and its body before any unpacking. An error's
body, which no caller of get, download, or fetch_new reads, is read then for the record;
get_once hands back every answer's body and headers.
"""

import http.client
import itertools
import socket
import ssl
import time
import urllib.error
import urllib.request
import zlib
from collections.abc import Callable, Collection, Iterable, Iterator
from contextlib import contextmanager, suppress
from contextvars import ContextVar
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from typing import IO, Any
from urllib.parse import urlsplit

from riffle import exchanges, times
from riffle.common.files import atomic_write
from riffle.common.times import http_date, parse
from riffle.config import data_dir
from riffle.sources import bodies, contract, outcomes, pace
from riffle.sources.contract import Headers, Outcome
from riffle.sources.http import Exchange, Sent, describe, user_agent

USER_AGENT = user_agent()
RETRY_STATUS = {429, 500, 502, 503, 504}
CHUNK = 1 << 20
# Bytes of a list fetch_new reads before deciding whether it's kept.
HEAD = 4096
# Bytes a second a body must average once its fetch's timeout is spent. A stalled answer
# already times out; this ends one that never stalls and never finishes.
SLOWEST = 16 << 10
# The most bytes of an answer read into memory: a page, an index, one set's prices. Far
# more than any is, so it stops only an answer that has gone wrong.
HELD = 256 << 20
# The most bytes of a file streamed to disk, set as far above the largest a source
# serves.
KEPT = 16 << 30
# The most redirects within one origin a request follows.
HOPS = 5
DEFAULT_PORTS = {"http": 80, "https": 443}
# Seconds: the longest wait a source may ask for before the next try.
PATIENCE = 300.0
# How long a host that throttled every try is left alone when it named no time, as long
# as the platform's sources pause by default (sources.pace.Limits).
PAUSE = timedelta(hours=1)

# (bytes so far, total bytes if known)
Progress = Callable[[int, int | None], None]

# The earlier collectors read an HTTP date (a Last-Modified) by this name: the one
# reader, which refuses a date that names no zone.
http_time = http_date


class FetchError(RuntimeError):
    """A source didn't answer, or answered with an error that retrying won't fix.

    Attributes:
        kind: The outcome the fetch came to, named as ``sources.outcomes.settle`` names
            it.
        status: The HTTP status that answered, when one did.
    """

    def __init__(
        self, why: str, kind: Outcome = Outcome.PARTIAL, status: int | None = None
    ) -> None:
        """Say why the fetch failed, the kind of failure, and the status, if any."""
        super().__init__(why)
        self.kind, self.status = kind, status


class NoAnswer(FetchError):
    """No answer at all, however many tries.

    The host is down or unreachable, so a source's other requests won't do better this
    run.
    """

    def __init__(self, why: str) -> None:
        """Say why no answer came."""
        super().__init__(why, Outcome.TRANSPORT)


class Untrusted(NoAnswer):
    """The host's certificate failed its check.

    Nothing it says is taken, and it isn't asked again.
    """


class Throttled(FetchError):
    """The host asked for a pause, and is asked nothing more until it ends.

    Attributes:
        until: When the pause ends; None when the time kept for it can't be read.
    """

    def __init__(
        self, why: str, until: datetime | None, status: int | None = None
    ) -> None:
        """Say why the host is left alone, and until when."""
        super().__init__(why, Outcome.THROTTLED, status)
        self.until = until


def _same_origin(asked: str, moved: str) -> bool:
    """Return whether a redirect stays on its host and port.

    Moving only that host from http to https also counts.
    """
    a, b = urlsplit(asked), urlsplit(moved)
    try:
        ports = (
            a.port or DEFAULT_PORTS.get(a.scheme),
            b.port or DEFAULT_PORTS.get(b.scheme),
        )
    except ValueError:
        return False
    if a.hostname is None or a.hostname != b.hostname:
        return False
    if a.scheme == b.scheme:
        return ports[0] == ports[1]
    return (a.scheme, b.scheme) == ("http", "https") and ports == (80, 443)


class _SameOrigin(urllib.request.HTTPRedirectHandler):
    """Follow redirects within the origin, up to HOPS, noting each hop while counting.

    Any other redirect comes back to the caller like any status that isn't a success.
    """

    def redirect_request(
        self,
        req: urllib.request.Request,
        fp: IO[bytes],
        code: int,
        msg: str,
        headers: http.client.HTTPMessage,
        newurl: str,
    ) -> urllib.request.Request | None:
        """Return the next hop's request, or None to leave the redirect unfollowed."""
        visited: dict[str, int] = getattr(req, "redirect_dict", {})
        if len(visited) >= HOPS or visited.get(newurl, 0) >= self.max_repeats:
            return None
        if not _same_origin(req.full_url, newurl):
            return None
        _note(times.now(), req.full_url, code)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


# Every request goes out through this: a redirect within its origin is followed, any
# other not.
urlopen = urllib.request.build_opener(_SameOrigin).open

_sent: ContextVar[list[Sent] | None] = ContextVar("sent", default=None)


@contextmanager
def counting() -> Iterator[list[Sent]]:
    """Note every request sent in the block, each try and failed connection included.

    Yields:
        The requests sent so far, filled in as the block runs.
    """
    sent: list[Sent] = []
    token = _sent.set(sent)
    try:
        yield sent
    finally:
        _sent.reset(token)


def _note(at: datetime, url: str, status: int | None) -> None:
    sent = _sent.get()
    if sent is not None:
        sent.append(Sent(at, url, status))


def retry_after(value: str | None, now: datetime) -> timedelta | None:
    """Return how long Retry-After asks for, as ``sources.pace.not_before`` reads it.

    Returns:
        The wait, or None when there's no header, it names no zone or no wait, or it's
        neither seconds nor an HTTP date.
    """
    until = pace.not_before(value, now)
    return None if until is None else until - now


def not_before_path(url: str) -> Path:
    """Return a host's file keeping the time it asked to be left alone until."""
    return data_dir() / "not-before" / (urlsplit(url).hostname or "unnamed")


def _left_alone(url: str) -> None:
    """Refuse a host whose pause still runs, or whose kept time can't be read.

    Forget a pause that's over.

    Raises:
        Throttled: The pause runs, or its file can't be read. That file is left as it
            is.
    """
    path = not_before_path(url)
    try:
        until = parse(path.read_text(encoding="utf-8").strip())
    except FileNotFoundError:
        return
    except (OSError, ValueError) as e:
        raise Throttled(
            f"not asked: {path} can't be read ({describe(e)}); mend or remove it", None
        ) from e
    if times.now() < until:
        raise Throttled(
            f"not asked: {path.name} asked to wait until {times.utc(until)}", until
        )
    path.unlink(missing_ok=True)


def _throttled(url: str, why: str, until: datetime, status: int | None) -> Throttled:
    """Keep the time a host is left alone until (not_before_path), and say so."""
    said = f"{why} until {times.utc(until)}"
    try:
        atomic_write(not_before_path(url), until.isoformat(timespec="seconds") + "\n")
    except OSError as e:
        return Throttled(f"{said}; it could not be kept ({describe(e)})", until, status)
    return Throttled(said, until, status)


def _settled(
    req: urllib.request.Request,
    answer: "_Answer",
    missing: Collection[int],
    now: datetime,
) -> contract.Fetched:
    """Judge an answer that isn't a success as the platform's sources judge answers."""
    exchange = Exchange(
        contract.Request(req.get_method(), req.full_url, tuple(req.header_items())),
        f"HTTP/1.1 {answer.status}",
        answer.pairs,
    )
    feed = contract.Feed(req.full_url, req.full_url, absent=tuple(missing))
    settled = outcomes.by_status(exchange, feed, now)
    if settled is None:
        raise AssertionError(
            f"HTTP {answer.status} was raised as an error, though it is a success"
        )
    return settled


def _failed(url: str, settled: contract.Fetched, now: datetime) -> FetchError:
    """Return the error an unsuccessful answer comes to, keeping a throttle's time."""
    if settled.outcome is not Outcome.THROTTLED:
        return FetchError(settled.detail, settled.outcome, settled.status)
    if settled.not_before is None:
        return _throttled(
            url, f"{settled.detail}, so not asked again", now + PAUSE, settled.status
        )
    return _throttled(
        url, f"{settled.detail}, and asked to wait", settled.not_before, settled.status
    )


def _unanswered(url: str, e: BaseException, why: str) -> NoAnswer:
    """Return Untrusted for a certificate that failed, else NoAnswer saying why."""
    reason = getattr(e, "reason", e)
    if isinstance(reason, ssl.SSLCertVerificationError):
        return Untrusted(
            f"{urlsplit(url).hostname}'s certificate failed its check "
            f"({describe(reason)})"
        )
    return NoAnswer(why)


class _Answer:
    """An answer read in its fetch's bounds: SLOWEST from its start, and limit bytes.

    Each piece is kept as received while the collector's exchanges are recorded. error
    marks a status urlopen raises for: its body is read only for that record, and by
    get_once.
    """

    def __init__(self, r: Any, error: bool, timeout: float, limit: int) -> None:
        """Start reading r, an answer urlopen returned or raised."""
        self.r, self.error, self.timeout, self.limit = r, error, timeout, limit
        self.started = time.monotonic()
        self.headers = r.headers if r.headers is not None else {}
        length = self.headers.get("Content-Length")
        self.total = int(length) if length and length.isdigit() else None
        self.received = 0
        self.ended = False
        self.kept: exchanges.Kept | None = None

    @property
    def status(self) -> int:
        """Return the answer's status."""
        return int(self.r.status)

    @property
    def pairs(self) -> Headers:
        """Return the answer's headers, in the order they came."""
        return tuple(self.headers.items())

    @property
    def whole(self) -> bool:
        """Return whether the whole body came, by Content-Length or else to its end."""
        return self.ended if self.total is None else self.received == self.total

    def read(self, size: int | None = None) -> bytes:
        """Return the body's next bytes as they arrive, size (or CHUNK) at most.

        Return nothing at its end.
        """
        if self.total is not None and self.total > self.limit:
            raise FetchError(
                f"an answer of {self.total:,} bytes, over the {self.limit:,} a fetch "
                "takes"
            )
        chunk: bytes = self.r.read1(size or CHUNK)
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
            raise FetchError(
                f"too slow: {self.received:,} bytes in {took:,.0f} seconds"
            )
        return chunk

    def body(self) -> bytes:
        """Return the whole body; one short of its Content-Length is a FetchError."""
        body = b"".join(iter(self.read, b""))
        if not self.whole:
            raise FetchError(
                f"answer cut off after {self.received:,} of {self.total:,} bytes"
            )
        return body

    def rest(self) -> bytes:
        """Return the rest of an error's body, as much as the fetch's bounds allow."""
        pieces: list[bytes] = []
        with suppress(FetchError, OSError, http.client.HTTPException):
            pieces.extend(iter(self.read, b""))
        return b"".join(pieces)

    def close(self) -> None:
        """Hang up, and end the exchange's record when it's being kept."""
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
        """Return the answer, closed when the block ends."""
        return self

    def __exit__(self, *exc: object) -> None:
        """Close the answer."""
        self.close()


def _ask(req: urllib.request.Request, timeout: float, limit: int) -> _Answer:
    """Send one request, noted while counting.

    Any status is an answer; no answer raises as urlopen does.
    """
    at = times.now()
    try:
        r, error = urlopen(req, timeout=timeout), False
    except urllib.error.HTTPError as e:
        r, error = e, True
    except BaseException:
        _note(at, req.full_url, None)
        raise
    # The last answer, from where the last hop led; the hops before it are noted as they
    # are made.
    _note(at, getattr(r, "url", None) or req.full_url, r.status)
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
    """Return an open answer, or None for a status in missing.

    A status in answers is returned as the answer it is (a 304). Stalls, throttles, and
    5xx are tried again; a throttle that asks for longer than PATIENCE, or outlasts the
    tries, is Throttled. Nothing is asked of a host whose pause still runs.
    """
    _left_alone(url)
    sent = {"User-Agent": USER_AGENT, "Accept": accept, **(headers or {})}
    req = urllib.request.Request(url, headers=sent)  # noqa: S310
    for attempt in range(retries + 1):
        backoff = 2.0 * (attempt + 1)
        last = attempt == retries
        try:
            answer = _ask(req, timeout, limit)
        # Timeouts, refusals, resets, a garbled answer.
        except (OSError, http.client.HTTPException) as e:
            why = (
                f"no answer after {retries + 1} tries "
                f"({getattr(e, 'reason', None) or describe(e)})"
            )
            failed = _unanswered(url, e, why)
            if last or isinstance(failed, Untrusted):
                raise failed from e
            wait = backoff
        else:
            if not answer.error or answer.status in answers:
                return answer
            answer.drop()
            if answer.status in missing:
                return None
            now = times.now()
            settled = _settled(req, answer, missing, now)
            wait = (
                backoff
                if settled.not_before is None
                else (settled.not_before - now).total_seconds()
            )
            if answer.status not in RETRY_STATUS or last or wait > PATIENCE:
                raise _failed(url, settled, now) from answer.r
        time.sleep(wait)
    raise AssertionError("unreachable")


def wait_online(
    *hosts: str, timeout: float = 120.0, pause: float = 5.0, port: int = 443
) -> float | None:
    """Return the seconds until any of hosts accepted a connection.

    Return None if none did within timeout.

    Hosts are tried in order. A job launchd runs as the Mac wakes starts before the
    network is back. One host that's down, or whose name won't resolve, doesn't make the
    network look down.
    """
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
    """A whole answer to get_reply."""

    body: bytes
    headers: dict[str, str]
    """Its headers, by lower-cased name: "last-modified"."""


def get_reply(
    url: str,
    accept: str = "*/*",
    timeout: float = 60,
    retries: int = 2,
    limit: int = HELD,
) -> Reply | None:
    """Return the whole body and the answer's headers, or None for 404."""
    answer = _open(url, accept, timeout, retries, limit)
    if answer is None:
        return None
    with answer:
        try:
            body = answer.body()
        except (OSError, http.client.HTTPException) as e:
            raise FetchError(f"answer broke off while reading ({describe(e)})") from e
        return Reply(
            body, {name.lower(): value for name, value in answer.headers.items()}
        )


def get(
    url: str,
    accept: str = "*/*",
    timeout: float = 60,
    retries: int = 2,
    limit: int = HELD,
) -> bytes | None:
    """Return the whole body, or None for 404."""
    reply = get_reply(url, accept, timeout, retries, limit)
    return None if reply is None else reply.body


@dataclass
class Answer:
    """One answer to get_once, whatever its status."""

    status: int
    url: str
    """Where the answer came from after a same-origin redirect, not the URL asked."""
    body: bytes
    retry_after: str | None = None
    """The Retry-After header, as sent."""
    headers: Headers = ()
    """As received, in order."""


def get_once(
    url: str, accept: str = "*/*", timeout: float = 60, limit: int = HELD
) -> Answer:
    """Send one request, no retries, so each attempt is one request its caller can log.

    Any HTTP status is an answer, with its body and headers: an error's body, which says
    why, is kept as far as it comes. A redirect to another origin is an answer, its
    Location among its headers.

    Raises:
        NoAnswer: No answer came; Untrusted for a certificate that failed its check.
        FetchError: The body of a success broke off, or ran past a bound.
    """
    headers = {"User-Agent": USER_AGENT, "Accept": accept}
    req = urllib.request.Request(url, headers=headers)  # noqa: S310
    try:
        answer = _ask(req, timeout, limit)
    except (OSError, http.client.HTTPException) as e:
        raise _unanswered(url, e, describe(e)) from e
    with answer:
        try:
            body = answer.rest() if answer.error else answer.body()
        except (OSError, http.client.HTTPException) as e:
            raise FetchError(describe(e)) from e
        asked = answer.headers.get("Retry-After")
        return Answer(
            answer.status, answer.r.geturl() or url, body, asked, answer.pairs
        )


# Why a download stops partway: timeouts, dropped connections, a cut-off chunked answer,
# and a gzip stream that isn't one.
_BROKEN = (OSError, http.client.HTTPException, zlib.error)


def _write(
    dest: Path,
    pieces: Iterable[bytes],
    total: int | None,
    progress: Progress | None,
    whole: Callable[[], bool],
) -> int:
    """Stream pieces to <dest>.part, renamed when whole, reporting progress per piece.

    Returns:
        The bytes written.

    Raises:
        FetchError: The answer broke off, or whole says it was cut short. Nothing is
            left behind.
    """
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_name(dest.name + ".part")
    done = 0
    try:
        with tmp.open("wb") as f:
            for piece in pieces:
                f.write(piece)
                done += len(piece)
                if progress:
                    progress(done, total)
    except _BROKEN as e:
        tmp.unlink(missing_ok=True)
        raise FetchError(
            f"download interrupted after {done:,} bytes ({describe(e)})"
        ) from e
    except BaseException:
        # Ctrl-C, or an answer past a bound: leave nothing half-written behind.
        tmp.unlink(missing_ok=True)
        raise
    if not whole():
        tmp.unlink(missing_ok=True)
        of = "" if total is None else f" of {total:,}"
        raise FetchError(f"download cut off after {done:,}{of} bytes")
    tmp.replace(dest)
    return done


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
    """Stream to dest, reporting progress per chunk.

    Returns:
        The bytes written, or None for a status in missing, 404 unless the caller says
        otherwise.
    """
    answer = _open(url, accept, timeout, retries, limit, missing)
    if answer is None:
        return None
    with answer:
        return _write(
            dest, iter(answer.read, b""), answer.total, progress, lambda: answer.whole
        )


@dataclass
class Fetched:
    """What fetch_new found.

    Its status is "unchanged" (a 304 for the ETag sent), "known" (hung up once the
    list's first bytes showed it's kept), or "new" (written to dest whole).
    """

    status: str
    head: bytes
    """The list's first bytes, unpacked; none when unchanged."""
    etag: str | None
    """The answer's, or the one sent when unchanged."""
    size: int = 0
    """Bytes written."""
    modified: datetime | None = None
    """The answer's Last-Modified, in UTC; none when unchanged."""
    headers: Headers = ()
    """The answer's, as received, in order."""
    unpacked: str | None = None
    """The encoding the list was served in and unpacked from before it was written, so
    the bytes written aren't the bytes served; None when they are."""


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
    """Send one request for a list that may already be kept; None for 404 (or missing).

    known gets the list's first HEAD bytes and says whether it's kept. A new list
    streams to dest as download does, gzip unpacked, and one cut off is a FetchError:
    short of its Content-Length, or a gzip stream that ends inside a member. So is one
    that unpacks to more than limit, or has anything but gzip members in it.
    """
    headers = {"Accept-Encoding": "gzip"} | ({"If-None-Match": etag} if etag else {})
    answer = _open(
        url, accept, timeout, retries, limit, missing, headers, answers=(304,)
    )
    if answer is None:
        return None
    said = answer.pairs
    if answer.status == 304:
        answer.drop()
        return Fetched("unchanged", b"", etag, headers=said)
    tag, modified = (
        answer.headers.get("ETag"),
        http_date(answer.headers.get("Last-Modified")),
    )
    packed = (answer.headers.get("Content-Encoding") or "").lower() == "gzip"
    gunzip = bodies.Inflater(limit) if packed else None
    step = HEAD

    def unpacked() -> Iterator[bytes]:
        while chunk := answer.read(step):
            try:
                yield from gunzip.pieces(chunk) if gunzip else (chunk,)
            except bodies.PastLimit as e:
                raise FetchError(
                    f"a list that unpacks to over the {limit:,} bytes a fetch takes"
                ) from e

    stream = unpacked()
    with answer:
        head = b""
        try:
            while len(head) < HEAD and (got := next(stream, None)) is not None:
                head += got
        except _BROKEN as e:
            raise FetchError(
                f"download interrupted after 0 bytes ({describe(e)})"
            ) from e
        if known(head[:HEAD]):
            return Fetched("known", head[:HEAD], tag, modified=modified, headers=said)
        step = CHUNK

        def whole() -> bool:
            return answer.whole and (gunzip is None or gunzip.whole)

        written = _write(dest, itertools.chain((head,), stream), None, progress, whole)
    return Fetched(
        "new", head[:HEAD], tag, written, modified, said, "gzip" if packed else None
    )
