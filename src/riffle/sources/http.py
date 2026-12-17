"""The one HTTP client for fetching: HTTP/1.1, a request a call, the answer as it came.

Every request names Riffle and where to reach it, has a time limit for each read and for
the whole fetch, and a size limit. A redirect is not followed: it is an answer like any
other, so nothing is fetched from a host nobody named. A request to a host the source's
definition does not list is refused before it is sent. The body is handed back exactly
as received, still compressed when the server compressed it; ``decoded`` unpacks a copy,
bounded, for code that needs to look inside. The request handed back is the one sent,
with the value of any credential it carried left out, so no record holds one.

A caller may give the client a rule, ``permit``, that is asked before every request and
answers with why the request may not go, or with nothing. robots.txt is obeyed this way,
whatever code inside a provider does the asking.

Nothing here raises for a network failure. The exchange says what happened, and every
request sent is remembered in ``Client.sent`` so that a budget counts what really went
out.
"""

import time
import zlib
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime
from urllib.parse import urlsplit

import httpx

from riffle.common import times
from riffle.common.installed import version
from riffle.sources import bodies
from riffle.sources.contract import Answered, Headers, Request

CONTACT = "https://github.com/riffletcg/riffle"
"""Where a source reaches the project: the live repository, with no redirect between."""
TIMEOUT = 60.0
DEADLINE = 900.0
CREDENTIALS = frozenset({"authorization"})
"""Request headers whose values are sent and never recorded."""
WITHHELD = "withheld"


def user_agent() -> str:
    """Name Riffle, its version, and where to reach it.

    Every request and the heartbeat name it so.
    """
    return f"riffle/{version()} (+{CONTACT})"


class Undecodable(ValueError):
    """A body doesn't unpack as its Content-Encoding says, or unpacks past its limit."""


@dataclass(frozen=True)
class Exchange(Answered):
    """One request and what came back, as it came."""

    request: Request
    status_line: str | None = None
    headers: Headers = ()
    body: bytes | None = None
    error: str = ""
    """Why no answer came, when none did."""
    cut: str = ""
    """Why the body stops short of the whole answer, when it does."""
    refused: str = ""
    """Why the request was never sent, when it was not."""


@dataclass(frozen=True)
class Sent:
    """One request sent: when, where, and the status that answered, if any did."""

    at: datetime
    url: str
    status: int | None


def _pairs(raw: Sequence[tuple[bytes, bytes]]) -> Headers:
    return tuple(
        (name.decode("latin-1"), value.decode("latin-1")) for name, value in raw
    )


def _withheld(headers: Headers) -> Headers:
    """Return request headers as they are recorded: a credential's value left out."""
    return tuple(
        (name, WITHHELD if name.lower() in CREDENTIALS else value)
        for name, value in headers
    )


class Client:
    """Sends one request at a time for one source and remembers each it sent."""

    def __init__(
        self,
        hosts: Sequence[str],
        *,
        timeout: float = TIMEOUT,
        deadline: float = DEADLINE,
        transport: httpx.BaseTransport | None = None,
        clock: Callable[[], datetime] = times.now,
        permit: Callable[[str], str] = lambda url: "",
    ) -> None:
        """Set up a client for a source's hosts.

        Args:
            hosts: The hosts a request may go to.
            timeout: The most seconds to wait for a connection or for any one read.
            deadline: The most seconds one fetch may take in all.
            transport: What carries the requests; the network when not given.
            clock: The clock a request's time is read from.
            permit: Asked before every request; says why it may not go, or nothing.
        """
        self.hosts = frozenset(hosts)
        self.permit = permit
        self.deadline = deadline
        self.clock = clock
        self.sent: list[Sent] = []
        self._http = httpx.Client(
            http2=False,
            follow_redirects=False,
            timeout=httpx.Timeout(timeout),
            transport=transport,
            headers={"User-Agent": user_agent(), "Accept-Encoding": "gzip"},
        )

    def close(self) -> None:
        """Close the client's connections."""
        self._http.close()

    def ask(
        self,
        url: str,
        *,
        accept: str = "*/*",
        headers: Mapping[str, str] | None = None,
        max_bytes: int,
        head: int | None = None,
    ) -> Exchange:
        """Send one GET and return the exchange.

        Args:
            url: Where to ask. It must be https, on a host this client was given.
            accept: The Accept header.
            headers: Further request headers, such as If-None-Match.
            max_bytes: The most body bytes to take. A longer body is cut and says so.
            head: Hang up after this many body bytes. The body is then a beginning only.
        """
        built = self._http.build_request(
            "GET", url, headers={"Accept": accept, **(headers or {})}
        )
        request = Request("GET", url, _withheld(_pairs(built.headers.raw)))
        parts = urlsplit(url)
        if parts.scheme != "https" or parts.hostname not in self.hosts:
            where = parts.hostname or url
            return Exchange(
                request,
                refused=f"{where} is not an https host this source's definition names",
            )
        refused = self.permit(url)
        if refused:
            return Exchange(request, refused=refused)
        started = time.monotonic()
        at = self.clock()
        try:
            response = self._http.send(built, stream=True)
        except httpx.HTTPError as e:
            self.sent.append(Sent(at, url, None))
            return Exchange(request, error=describe(e))
        self.sent.append(Sent(at, url, response.status_code))
        line = (
            f"{response.http_version} {response.status_code} {response.reason_phrase}"
        ).rstrip()
        answered = _pairs(response.headers.raw)
        most = max_bytes if head is None else min(head, max_bytes)
        body = bytearray()
        cut = ""
        try:
            # Pieces are taken as they arrive, so one that breaks off keeps every byte
            # that came.
            for chunk in response.iter_raw():
                body += chunk
                if len(body) > most:
                    del body[most:]
                    cut = _over(most, head is not None)
                    break
                if time.monotonic() - started > self.deadline:
                    cut = f"the fetch took longer than {self.deadline:,.0f} seconds"
                    break
        except httpx.HTTPError as e:
            cut = f"the answer broke off after {len(body):,} bytes ({describe(e)})"
        finally:
            response.close()
        length = response.headers.get("Content-Length", "")
        if not cut and length.isdigit() and len(body) != int(length):
            cut = (
                f"the answer is {len(body):,} bytes, short of the {int(length):,} it "
                "said it had"
            )
        return Exchange(request, line, answered, bytes(body), cut=cut)


def describe(error: BaseException) -> str:
    """Say why something failed: the error's message, or its kind when it has none."""
    return str(error) or type(error).__name__


def _over(most: int, asked_for_head: bool) -> str:
    if asked_for_head:
        return f"hung up after its first {most:,} bytes, as asked"
    return f"the answer runs past the feed's limit of {most:,} bytes"


def decoded(exchange: Exchange, most: int, partial: bool = False) -> bytes:
    """Return the body after content decoding, at most ``most`` bytes of it.

    Args:
        exchange: An exchange with a body.
        most: The most bytes the body may unpack to.
        partial: Accept a body that stops early, and return what it unpacks to so far.

    Raises:
        Undecodable: The body is not whole in its encoding, or unpacks past ``most``.
    """
    body = exchange.body or b""
    encoding = (exchange.header("Content-Encoding") or "identity").strip().lower()
    if encoding == "identity":
        if len(body) > most and not partial:
            raise Undecodable(
                f"the body is {len(body):,} bytes, past the limit of {most:,}"
            )
        return body[:most]
    if encoding not in ("gzip", "x-gzip", "deflate"):
        raise Undecodable(f"the body is encoded as {encoding}, which was not asked for")
    return _inflated(body, encoding, most, partial)


def _inflated(body: bytes, encoding: str, most: int, partial: bool) -> bytes:
    """Unpack a gzip or deflate body as ``decoded`` does."""
    out = bytearray()
    try:
        for piece in bodies.inflated(
            body, most, bodies.GZIP if "gzip" in encoding else zlib.MAX_WBITS
        ):
            out += piece
    except bodies.PastLimit as e:
        if partial:
            return bytes(out)
        raise Undecodable(f"the body {e}") from e
    except zlib.error as e:
        if partial and out:
            return bytes(out)
        raise Undecodable(f"the body is not whole {encoding} ({e})") from e
    except EOFError as e:
        if partial:
            return bytes(out)
        raise Undecodable(f"the body ends before its {encoding} stream does") from e
    return bytes(out)
