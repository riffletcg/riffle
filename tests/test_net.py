"""riffle.net against a stand-in for its opener.

It covers retries, throttles, failures, and a fetch's bounds.
"""

import gzip
import hashlib
import http.client
import inspect
import io
import re
import ssl
import urllib.error
import urllib.request
import urllib.response
import zlib
from datetime import UTC, datetime, timedelta
from urllib.parse import urljoin

import pytest

from riffle import net
from riffle.sources.contract import Outcome
from tests.conftest import network

NOW = datetime(2026, 9, 21, 12, 0, tzinfo=UTC)


class Resp(io.BytesIO):
    """A 200: readable as its bytes arrive (read1), usable in `with`, with headers."""

    def __init__(self, body: bytes, length: bool = True):
        super().__init__(body)
        self.status = 200
        self.headers = {"Content-Length": str(len(body))} if length else {}


def http_error(code: int, retry_after: str | None = None) -> urllib.error.HTTPError:
    headers = {"Retry-After": retry_after} if retry_after else {}
    return urllib.error.HTTPError("https://example.test", code, "x", headers, None)


@pytest.fixture
def server(monkeypatch):
    """Answers queued per test; records every request and every sleep."""
    state = {"answers": [], "requests": [], "sleeps": []}

    def urlopen(req, timeout):
        state["requests"].append(req)
        answer = state["answers"].pop(0)
        if isinstance(answer, urllib.error.HTTPError):
            # urllib's error names the address that answered.
            answer.url = req.full_url
        if isinstance(answer, BaseException):
            raise answer
        return answer

    monkeypatch.setattr(net, "urlopen", urlopen)
    monkeypatch.setattr(net.time, "sleep", state["sleeps"].append)
    monkeypatch.setattr(net.times, "now", lambda: NOW)
    return state


def test_every_request_identifies_the_tool(server):
    server["answers"] = [Resp(b"ok")]
    net.get("https://example.test", accept="application/json")
    req = server["requests"][0]
    ua = req.get_header("User-agent")
    assert ua.startswith("riffle/") and "(+https://github.com/riffletcg/riffle)" in ua
    assert req.get_header("Accept") == "application/json"


def test_stalls_are_retried_with_growing_waits(server):
    server["answers"] = [TimeoutError("slow"), TimeoutError("slow"), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [2.0, 4.0]


def test_gives_up_after_the_last_retry(server):
    server["answers"] = [urllib.error.URLError("down")] * 3
    with pytest.raises(net.NoAnswer, match=r"no answer after 3 tries \(down\)"):
        net.get("https://example.test")
    assert len(server["requests"]) == 3


def test_any_connection_error_is_retried_then_no_answer(server):
    server["answers"] = [
        OSError(65, "No route to host"),
        OSError(65, "No route to host"),
        Resp(b"ok"),
    ]
    assert net.get("https://example.test") == b"ok"
    server["answers"] = [ConnectionRefusedError()] * 3
    with pytest.raises(
        net.NoAnswer, match=r"no answer after 3 tries \(ConnectionRefusedError\)"
    ):
        net.get("https://example.test")


def test_rate_limit_waits_for_retry_after(server):
    server["answers"] = [http_error(429, retry_after="7"), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [7.0]


def test_rate_limit_waits_until_the_date_retry_after_names(server):
    server["answers"] = [
        http_error(429, retry_after="Mon, 21 Sep 2026 12:01:30 GMT"),
        Resp(b"ok"),
    ]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [90.0]


def test_rate_limit_without_retry_after_uses_the_backoff(server):
    server["answers"] = [http_error(429), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [2.0]


@pytest.mark.parametrize(
    ("value", "until"),
    [
        ("301", datetime(2026, 9, 21, 12, 5, 1, tzinfo=UTC)),
        ("Mon, 21 Sep 2026 14:00:00 GMT", datetime(2026, 9, 21, 14, tzinfo=UTC)),
        ("Tue, 22 Sep 2026 12:00:00 GMT", datetime(2026, 9, 22, 12, tzinfo=UTC)),
    ],
    ids=["seconds", "a date", "a date a day ahead"],
)
def test_a_wait_longer_than_a_fetch_has_patience_for_is_not_slept_and_is_kept(
    server, value, until
):
    server["answers"] = [http_error(503, retry_after=value), Resp(b"ok")]
    with pytest.raises(
        net.Throttled,
        match=f"HTTP 503, and asked to wait until {until:%Y-%m-%d %H:%M} UTC",
    ) as e:
        net.get("https://example.test")
    assert (
        e.value.until == until
        and server["sleeps"] == []
        and len(server["requests"]) == 1
    )
    assert (
        net.not_before_path("https://example.test").read_text()
        == until.isoformat() + "\n"
    )


@pytest.mark.parametrize(
    ("retry_after", "sleeps", "until"),
    [
        (None, [2.0, 4.0], NOW + net.PAUSE),
        ("7", [7.0, 7.0], NOW + timedelta(seconds=7)),
    ],
    ids=["no time named", "a short time named"],
)
def test_a_throttle_outlasting_the_tries_keeps_a_time_and_asks_the_host_nothing_more(
    server, retry_after, sleeps, until
):
    server["answers"] = [http_error(429, retry_after)] * 3
    with pytest.raises(
        net.Throttled, match=f"HTTP 429, .* until {until:%Y-%m-%d %H:%M} UTC"
    ) as e:
        net.get("https://example.test/a")
    assert (e.value.until, server["sleeps"]) == (until, sleeps)
    assert (
        net.not_before_path("https://example.test").read_text()
        == until.isoformat() + "\n"
    )
    with pytest.raises(net.Throttled, match=r"not asked: example\.test asked to wait"):
        net.get("https://example.test/b")
    assert len(server["requests"]) == 3


def test_a_host_that_asked_for_a_long_wait_is_asked_nothing_until_it_is_over(
    server, monkeypatch, tmp_path
):
    server["answers"] = [http_error(429, retry_after="3600"), Resp(b"ok"), Resp(b"ok")]
    with pytest.raises(net.Throttled, match="HTTP 429"):
        net.get("https://example.test/a")
    kept = net.not_before_path("https://example.test/b")
    assert (
        kept.read_text() == "2026-09-21T13:00:00+00:00\n"
        and kept.name == "example.test"
    )
    # A run five minutes later, which knows only what is on disk.
    monkeypatch.setattr(net.times, "now", lambda: NOW + timedelta(minutes=5))
    for fetch in (
        lambda: net.get("https://example.test/b"),
        lambda: net.download("https://example.test/c", tmp_path / "c"),
        lambda: net.fetch_new("https://example.test/d", tmp_path / "d", never_kept),
    ):
        with pytest.raises(
            net.Throttled,
            match=r"not asked: example\.test asked to wait until 2026-09-21 13:00",
        ):
            fetch()
    assert len(server["requests"]) == 1 and list(tmp_path.iterdir()) == []
    # Another host is asked as ever, and this one again once the time has come.
    assert net.get("https://other.test/a") == b"ok"
    monkeypatch.setattr(net.times, "now", lambda: NOW + timedelta(hours=2))
    assert net.get("https://example.test/b") == b"ok" and not kept.exists()


@pytest.mark.parametrize(
    "written",
    ["soon", "2026-09-21T14:00:00"],
    ids=["not a time", "a time with no zone"],
)
def test_a_wait_that_can_t_be_read_back_holds_the_host_up_and_is_left_as_it_is(
    server, written
):
    kept = net.not_before_path("https://example.test")
    kept.parent.mkdir(parents=True)
    kept.write_text(written)
    with pytest.raises(net.Throttled, match=f"not asked: {kept} can't be read") as e:
        net.get("https://example.test")
    assert (
        e.value.until is None
        and server["requests"] == []
        and kept.read_text() == written
    )


def test_a_wait_that_can_t_be_kept_says_so(server, monkeypatch):
    def full(path, data):
        raise OSError(28, "No space left on device")

    monkeypatch.setattr(net, "atomic_write", full)
    server["answers"] = [http_error(429, retry_after="3600")]
    with pytest.raises(
        net.Throttled,
        match=r"HTTP 429, and asked to wait until .*; it could not be kept",
    ):
        net.get("https://example.test")


def test_how_long_a_retry_after_asks_for():
    assert net.retry_after("120", NOW) == timedelta(minutes=2)
    assert net.retry_after("Mon, 21 Sep 2026 14:00:00 GMT", NOW) == timedelta(hours=2)
    # The last is a date with no zone.
    for value in (None, "0", "soon", "inf", "Mon, 21 Sep 2026 14:00:00 -0000"):
        assert net.retry_after(value, NOW) is None


def test_404_is_an_answer_not_a_failure(server):
    server["answers"] = [http_error(404)]
    assert net.get("https://example.test") is None
    assert server["sleeps"] == []
    server["answers"] = [http_error(404)]
    assert net.get_reply("https://example.test") is None


def test_a_reply_carries_the_answers_headers_by_lower_case_name(server):
    answer = Resp(b"ok")
    answer.headers["Last-Modified"] = "Sun, 27 Sep 2026 20:04:00 GMT"
    server["answers"] = [answer]
    reply = net.get_reply("https://example.test")
    assert reply == net.Reply(
        b"ok", {"content-length": "2", "last-modified": "Sun, 27 Sep 2026 20:04:00 GMT"}
    )


def test_client_errors_are_not_retried(server):
    server["answers"] = [http_error(403)]
    with pytest.raises(net.FetchError, match="HTTP 403"):
        net.get("https://example.test")
    assert len(server["requests"]) == 1


CERTIFICATE = ssl.SSLCertVerificationError(1, "certificate verify failed")


@pytest.mark.parametrize(
    ("answers", "error", "kind", "status"),
    [
        ([http_error(401)], net.FetchError, Outcome.PARTIAL, 401),
        ([http_error(403)], net.FetchError, Outcome.PARTIAL, 403),
        ([http_error(410)], net.FetchError, Outcome.PARTIAL, 410),
        ([http_error(451)], net.FetchError, Outcome.PARTIAL, 451),
        ([http_error(429)] * 3, net.Throttled, Outcome.THROTTLED, 429),
        ([http_error(503)] * 3, net.FetchError, Outcome.TRANSPORT, 503),
        ([urllib.error.URLError("down")] * 3, net.NoAnswer, Outcome.TRANSPORT, None),
        ([urllib.error.URLError(CERTIFICATE)], net.Untrusted, Outcome.TRANSPORT, None),
    ],
    ids=[
        "401",
        "403",
        "410",
        "451",
        "429 every try",
        "503 every try",
        "no answer",
        "a certificate refused",
    ],
)
def test_each_way_a_fetch_fails_comes_back_as_its_own_kind(
    server, answers, error, kind, status
):
    server["answers"] = list(answers)
    with pytest.raises(error) as e:
        net.get("https://example.test")
    assert type(e.value) is error and (e.value.kind, e.value.status) == (kind, status)
    assert len(server["requests"]) == len(answers)


def test_a_certificate_that_fails_its_check_is_not_asked_again(server):
    server["answers"] = [urllib.error.URLError(CERTIFICATE)]
    with pytest.raises(
        net.Untrusted, match=r"example\.test's certificate failed its check"
    ):
        net.get_once("https://example.test")
    assert server["sleeps"] == []


def test_every_request_sent_is_counted_each_try_and_each_failed_connection_included(
    server,
):
    server["answers"] = [
        http_error(503),
        ConnectionResetError("reset"),
        Resp(b"ok"),
        http_error(404),
    ]
    with net.counting() as sent:
        assert net.get("https://example.test/a") == b"ok"
        assert net.get_once("https://example.test/b").status == 404
    assert [(each.at, each.url, each.status) for each in sent] == [
        (NOW, "https://example.test/a", 503),
        (NOW, "https://example.test/a", None),
        (NOW, "https://example.test/a", 200),
        (NOW, "https://example.test/b", 404),
    ]


@pytest.fixture
def site(monkeypatch):
    """Pages behind urllib's handlers, so its redirects are net's to follow or refuse.

    Each address maps to a redirect's target, or to a page's body; any other is a 404.
    Returns the pages, to fill in, and every address asked, in order.
    """
    pages, asked = {}, []

    def answer(handler, req) -> urllib.response.addinfourl:
        asked.append(req.full_url)
        page = pages.get(req.full_url)
        headers = http.client.HTTPMessage()
        if isinstance(page, str):
            headers["Location"] = page
            code, msg, body = 302, "Found", b"moved"
        else:
            code, msg, body = (
                (404, "Not Found", b"") if page is None else (200, "OK", page)
            )
        served = urllib.response.addinfourl(
            io.BytesIO(body), headers, req.full_url, code
        )
        served.msg = msg
        return served

    monkeypatch.setattr(urllib.request.HTTPSHandler, "https_open", answer)
    monkeypatch.setattr(urllib.request.HTTPHandler, "http_open", answer)
    return pages, asked


@pytest.mark.parametrize(
    ("asked", "moved"),
    [
        ("https://a.test/x", "/y"),
        ("http://a.test/x", "https://a.test/x"),
        ("https://a.test:8443/x", "https://a.test:8443/y"),
    ],
    ids=[
        "a page moved on its site",
        "http to https on its host",
        "the same host and port",
    ],
)
def test_a_redirect_within_its_origin_is_followed_and_each_hop_counted(
    site, asked, moved
):
    pages, sent_to = site
    landed = urljoin(asked, moved)
    pages.update({asked: moved, landed: b"page"})
    with net.counting() as sent:
        assert net.get(asked) == b"page"
        answer = net.get_once(asked)
    assert (answer.status, answer.url, answer.body) == (200, landed, b"page")
    assert sent_to == [asked, landed] * 2
    assert [(each.url, each.status) for each in sent] == [
        (asked, 302),
        (landed, 200),
    ] * 2


@pytest.mark.parametrize(
    "moved",
    [
        "http://a.test/x",
        "https://b.test/x",
        "https://a.test:8443/x",
        "https://a.test:port/x",
    ],
    ids=["to http", "to another host", "to another port", "to a port that isn't one"],
)
def test_a_redirect_out_of_its_origin_is_handed_back_and_where_it_points_is_never_asked(
    site, moved
):
    pages, sent_to = site
    pages["https://a.test/x"] = moved
    with net.counting() as sent:
        with pytest.raises(
            net.FetchError, match=f"HTTP 302 to {re.escape(moved)}, not followed"
        ) as e:
            net.get("https://a.test/x")
        answer = net.get_once("https://a.test/x")
    assert (e.value.kind, e.value.status) == (Outcome.PARTIAL, 302)
    assert (answer.status, answer.url, answer.body) == (
        302,
        "https://a.test/x",
        b"moved",
    )
    assert dict(answer.headers)["Location"] == moved
    assert sent_to == ["https://a.test/x"] * 2 and len(sent) == 2


def test_a_request_follows_five_hops_at_most(site):
    pages, sent_to = site
    pages.update({f"https://a.test/{n}": f"/{n + 1}" for n in range(10)})
    with (
        net.counting() as sent,
        pytest.raises(net.FetchError, match="HTTP 302 to /6, not followed"),
    ):
        net.get("https://a.test/0")
    assert sent_to == [f"https://a.test/{n}" for n in range(net.HOPS + 1)]
    assert [each.status for each in sent] == [302] * (net.HOPS + 1)


def test_download_streams_in_chunks_and_reports_progress(server, tmp_path, monkeypatch):
    monkeypatch.setattr(net, "CHUNK", 4)
    server["answers"] = [Resp(b"0123456789")]
    seen = []
    dest = tmp_path / "sub" / "file.bin"
    assert (
        net.download(
            "https://example.test", dest, progress=lambda d, t: seen.append((d, t))
        )
        == 10
    )
    assert dest.read_bytes() == b"0123456789"
    assert seen == [(4, 10), (8, 10), (10, 10)]
    assert not (tmp_path / "sub" / "file.bin.part").exists()


def test_download_without_content_length_reports_unknown_total(server, tmp_path):
    server["answers"] = [Resp(b"abc", length=False)]
    seen = []
    net.download(
        "https://example.test", tmp_path / "f", progress=lambda d, t: seen.append(t)
    )
    assert seen == [None]


def test_interrupted_download_leaves_no_file(server, tmp_path):
    class Dropped(Resp):
        def read1(self, n=-1):
            raise ConnectionResetError("reset")

    server["answers"] = [Dropped(b"")]
    dest = tmp_path / "f"
    with pytest.raises(net.FetchError, match="interrupted"):
        net.download("https://example.test", dest)
    assert not dest.exists() and not (tmp_path / "f.part").exists()


def test_cancelled_download_preserves_the_old_file_and_removes_the_partial(
    server, tmp_path
):
    server["answers"] = [Resp(b"new contents")]
    dest = tmp_path / "f"
    dest.write_bytes(b"old contents")

    def cancel(done, total):
        raise KeyboardInterrupt

    with pytest.raises(KeyboardInterrupt):
        net.download("https://example.test", dest, progress=cancel)

    assert dest.read_bytes() == b"old contents"
    assert not (tmp_path / "f.part").exists()


def test_a_chunked_download_cut_off_is_a_fetch_error(server, tmp_path):
    class CutOff(Resp):
        def read1(self, n=-1):
            raise http.client.IncompleteRead(b"par", 10)

    server["answers"] = [CutOff(b"", length=False)]
    with pytest.raises(
        net.FetchError,
        match=r"interrupted after 0 bytes \(IncompleteRead\(3 bytes read",
    ):
        net.download("https://example.test", tmp_path / "f")
    assert list(tmp_path.iterdir()) == []


def test_a_download_short_of_its_content_length_is_kept_nowhere(server, tmp_path):
    short = Resp(b"01234")
    # The server promised 10 bytes and closed after 5.
    short.headers = {"Content-Length": "10"}
    server["answers"] = [short]
    with pytest.raises(net.FetchError, match="cut off after 5 of 10 bytes"):
        net.download("https://example.test", tmp_path / "f")
    assert list(tmp_path.iterdir()) == []


def test_an_answer_cut_off_mid_read_is_a_fetch_error(server):
    class CutOff(Resp):
        def read1(self, n=-1):
            raise http.client.IncompleteRead(b"{", 100)

    server["answers"] = [CutOff(b"")]
    with pytest.raises(net.FetchError, match="answer broke off while reading"):
        net.get("https://example.test")


def test_a_timeout_mid_read_is_a_fetch_error_and_not_no_answer(server):
    class Stalled(Resp):
        def read1(self, n=-1):
            raise TimeoutError("timed out")

    server["answers"] = [Stalled(b"")]
    with pytest.raises(
        net.FetchError, match=r"answer broke off while reading \(timed out\)"
    ) as e:
        net.get("https://example.test")
    assert not isinstance(e.value, net.NoAnswer)


def test_a_garbled_status_line_is_retried(server):
    server["answers"] = [http.client.BadStatusLine("garbage"), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [2.0]


def test_download_404_writes_nothing(server, tmp_path):
    server["answers"] = [http_error(404)]
    assert net.download("https://example.test", tmp_path / "f") is None
    assert list(tmp_path.iterdir()) == []


def test_a_download_can_name_other_statuses_that_mean_missing(server, tmp_path):
    server["answers"] = [http_error(403)]
    assert (
        net.download("https://example.test", tmp_path / "f", missing=(403, 404)) is None
    )
    server["answers"] = [http_error(403)]
    # 404 only, unless the caller says otherwise.
    with pytest.raises(net.FetchError, match="HTTP 403"):
        net.download("https://example.test", tmp_path / "f")
    assert list(tmp_path.iterdir()) == []


class Answered(Resp):
    """A response that says where it came from."""

    def __init__(self, body: bytes, url: str, status: int = 200):
        super().__init__(body)
        self.status, self.url = status, url

    def geturl(self) -> str:
        return self.url


def test_get_once_is_one_request_and_any_status_is_an_answer(server):
    server["answers"] = [
        Answered(b"page", "https://example.test/asked"),
        http_error(503),
        http_error(404),
    ]
    first = net.get_once("https://example.test/asked", accept="text/html")
    assert (first.status, first.url, first.body) == (
        200,
        "https://example.test/asked",
        b"page",
    )
    assert net.get_once("https://example.test/asked").status == 503
    assert net.get_once("https://example.test/asked").status == 404
    assert len(server["requests"]) == 3 and server["sleeps"] == []
    assert server["requests"][0].get_header("Accept") == "text/html"


def test_get_once_carries_a_retry_after(server):
    asked = Answered(b"page", "https://example.test/asked")
    asked.headers["Retry-After"] = "120"
    server["answers"] = [
        asked,
        http_error(429, "Mon, 21 Sep 2026 14:00:00 GMT"),
        http_error(503),
    ]
    assert net.get_once("https://example.test/asked").retry_after == "120"
    assert (
        net.get_once("https://example.test/asked").retry_after
        == "Mon, 21 Sep 2026 14:00:00 GMT"
    )
    assert net.get_once("https://example.test/asked").retry_after is None


def test_get_once_keeps_an_error_s_body_and_every_answer_s_headers(server):
    said = {"Content-Type": "text/plain", "Retry-After": "600"}
    refused = urllib.error.HTTPError(
        URL, 403, "Forbidden", said, io.BytesIO(b"blocked: too many requests")
    )
    server["answers"] = [refused]
    answer = net.get_once(URL)
    assert (answer.status, answer.body) == (403, b"blocked: too many requests")
    assert answer.headers == (("Content-Type", "text/plain"), ("Retry-After", "600"))


def test_get_once_with_no_answer_is_no_answer(server):
    server["answers"] = [TimeoutError("timed out")]
    with pytest.raises(net.NoAnswer, match="timed out"):
        net.get_once("https://example.test")


@pytest.mark.parametrize(
    "value",
    [
        "-5",
        "0",
        "nan",
        "inf",
        "soon",
        "7.5",
        "80000000000000",
        "Mon, 21 Sep 2026 11:59:00 GMT",
    ],
)
def test_a_retry_after_that_names_no_wait_gets_the_backoff(server, value):
    server["answers"] = [http_error(503, retry_after=value), Resp(b"ok")]
    # time.sleep would raise on -5 or nan.
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [2.0]


def test_the_network_is_up_when_any_host_answers(monkeypatch):
    tried = network(monkeypatch, up_after=0, down=("api.scryfall.com",))
    assert net.wait_online("api.scryfall.com", "mtgjson.com", "tcgcsv.com") is not None
    assert [host for host, _v in tried] == ["api.scryfall.com", "mtgjson.com"]


# ---- fetch_new: a list that may be one already kept ----------------------------------

LIST = (
    b'{"meta": {"as_of": "2026-09-29T06:36:03Z"}, "data": ['
    + b'{"a": 1},' * 3000
    + b'{"a": 2}]}'
)
URL = "https://example.test/list"


class Answer(Resp):
    """A 200 with the headers a store sends."""

    def __init__(
        self, body: bytes, headers: dict[str, str] | None = None, length: bool = True
    ):
        super().__init__(body, length)
        self.headers = {**self.headers, **(headers or {})}
        self.sent = 0

    def geturl(self) -> str:
        return URL

    def read1(self, size=-1):
        chunk = super().read1(size)
        self.sent += len(chunk)
        return chunk


class Dropping(Answer):
    """An answer that breaks off after its first read."""

    def __init__(self, body: bytes, error: BaseException):
        super().__init__(body)
        self.error, self.reads = error, 0

    def read1(self, size=-1):
        self.reads += 1
        if self.reads > 1:
            raise self.error
        return super().read1(size)


def never_kept(head: bytes) -> bool:
    return False


def test_fetch_new_asks_for_gzip_and_sends_the_last_etag(server, tmp_path):
    server["answers"] = [http_error(304)]
    got = net.fetch_new(URL, tmp_path / "list", never_kept, etag='"v1"')
    assert got == net.Fetched("unchanged", b"", '"v1"')
    req = server["requests"][0]
    assert (
        req.get_header("Accept-encoding") == "gzip"
        and req.get_header("If-none-match") == '"v1"'
    )
    assert list(tmp_path.iterdir()) == []


def test_fetch_new_with_no_etag_to_send_asks_plainly(server, tmp_path):
    server["answers"] = [Answer(LIST)]
    net.fetch_new(URL, tmp_path / "list", never_kept)
    assert server["requests"][0].get_header("If-none-match") is None


def test_a_list_already_kept_is_hung_up_on_after_its_first_bytes(server, tmp_path):
    answer = Answer(LIST, {"ETag": '"v2"'})
    server["answers"] = [answer]
    seen = []
    got = net.fetch_new(URL, tmp_path / "list", lambda head: seen.append(head) or True)
    assert got == net.Fetched(
        "known", LIST[: net.HEAD], '"v2"', headers=tuple(answer.headers.items())
    )
    assert (
        seen == [LIST[: net.HEAD]]
        and answer.closed
        and answer.sent == net.HEAD < len(LIST)
    )
    assert list(tmp_path.iterdir()) == []


def test_a_new_list_sent_gzipped_is_written_unpacked_and_says_so(server, tmp_path):
    answer = Answer(gzip.compress(LIST), {"Content-Encoding": "gzip", "ETag": '"v3"'})
    server["answers"] = [answer]
    progress = []
    got = net.fetch_new(
        URL,
        tmp_path / "list",
        never_kept,
        progress=lambda done, total: progress.append((done, total)),
    )
    said = tuple(answer.headers.items())
    assert got == net.Fetched(
        "new", LIST[: net.HEAD], '"v3"', len(LIST), headers=said, unpacked="gzip"
    )
    assert (tmp_path / "list").read_bytes() == LIST and progress[-1] == (
        len(LIST),
        None,
    )


def test_a_new_list_sent_plain_is_kept_as_sent(server, tmp_path):
    server["answers"] = [Answer(LIST)]
    progress = []
    got = net.fetch_new(
        URL,
        tmp_path / "list",
        never_kept,
        progress=lambda done, total: progress.append(done),
    )
    assert got is not None and (got.status, got.size, got.unpacked) == (
        "new",
        len(LIST),
        None,
    )
    kept = (tmp_path / "list").read_bytes()
    assert hashlib.sha256(kept).digest() == hashlib.sha256(LIST).digest()
    assert progress == [net.HEAD, len(LIST)]


def test_a_list_found_carries_its_last_modified_in_utc(server, tmp_path):
    stamp = {"Last-Modified": "Tue, 29 Sep 2026 08:12:38 +0200"}
    server["answers"] = [Answer(LIST, stamp), Answer(LIST, stamp)]
    new = net.fetch_new(URL, tmp_path / "list", never_kept)
    known = net.fetch_new(URL, tmp_path / "other", lambda head: True)
    at = datetime(2026, 9, 29, 6, 12, 38, tzinfo=UTC)
    assert new is not None and new.modified == at
    assert known is not None and known.modified == at


def test_a_gzip_list_that_never_ends_is_cut_off(server, tmp_path):
    server["answers"] = [
        Answer(gzip.compress(LIST)[:-20], {"Content-Encoding": "gzip"}, length=False)
    ]
    with pytest.raises(net.FetchError, match="download cut off after"):
        net.fetch_new(URL, tmp_path / "list", never_kept)
    assert list(tmp_path.iterdir()) == []


def test_a_gzip_list_of_two_members_is_written_whole(server, tmp_path, monkeypatch):
    # A small step makes each member unpack across many reads and many pieces.
    monkeypatch.setattr(net, "CHUNK", 7)
    half = len(LIST) // 2
    server["answers"] = [
        Answer(
            gzip.compress(LIST[:half]) + gzip.compress(LIST[half:]),
            {"Content-Encoding": "gzip"},
        )
    ]
    got = net.fetch_new(URL, tmp_path / "list", never_kept)
    assert got is not None and got.size == len(LIST)
    assert (tmp_path / "list").read_bytes() == LIST


def test_a_gzip_list_with_more_after_its_last_member_is_refused(server, tmp_path):
    server["answers"] = [
        Answer(gzip.compress(LIST) + b"not gzip", {"Content-Encoding": "gzip"})
    ]
    with pytest.raises(net.FetchError, match="download interrupted"):
        net.fetch_new(URL, tmp_path / "list", never_kept)
    assert list(tmp_path.iterdir()) == []


def test_a_list_short_of_its_length_is_cut_off(server, tmp_path):
    answer = Answer(LIST)
    answer.headers["Content-Length"] = str(len(LIST) + 10)
    server["answers"] = [answer]
    with pytest.raises(net.FetchError, match="download cut off after"):
        net.fetch_new(URL, tmp_path / "list", never_kept)
    assert list(tmp_path.iterdir()) == []


def test_a_list_that_says_gzip_but_isn_t_is_a_fetch_error(server, tmp_path):
    server["answers"] = [Answer(b"not gzip at all" * 50, {"Content-Encoding": "gzip"})]
    with pytest.raises(net.FetchError, match="download interrupted after 0 bytes"):
        net.fetch_new(URL, tmp_path / "list", never_kept)


def test_a_list_broken_off_partway_leaves_nothing(server, tmp_path):
    server["answers"] = [Dropping(LIST, ConnectionResetError("reset"))]
    with pytest.raises(net.FetchError, match="download interrupted after 4,096 bytes"):
        net.fetch_new(URL, tmp_path / "list", never_kept)
    assert list(tmp_path.iterdir()) == []


def test_ctrl_c_partway_through_a_list_leaves_nothing(server, tmp_path):
    server["answers"] = [Dropping(LIST, KeyboardInterrupt())]
    with pytest.raises(KeyboardInterrupt):
        net.fetch_new(URL, tmp_path / "list", never_kept)
    assert list(tmp_path.iterdir()) == []


def test_fetch_new_404_is_none(server, tmp_path):
    server["answers"] = [http_error(404)]
    assert net.fetch_new(URL, tmp_path / "list", never_kept) is None


# ---- the bounds on a fetch: its size and its time ------------------------------------


def test_an_answer_that_says_it_is_over_the_size_a_fetch_takes_is_refused_unread(
    server,
):
    answer = Answer(b"x" * 100)
    server["answers"] = [answer]
    with pytest.raises(
        net.FetchError, match="an answer of 100 bytes, over the 99 a fetch takes"
    ):
        net.get(URL, limit=99)
    assert answer.sent == 0 and answer.closed and server["sleeps"] == []


@pytest.mark.parametrize("fetch", [net.get, net.get_reply, net.get_once])
def test_an_answer_that_runs_over_the_size_a_fetch_takes_is_given_up_on(
    server, monkeypatch, fetch
):
    monkeypatch.setattr(net, "CHUNK", 40)
    answer = Answer(b"x" * 1000, length=False)
    server["answers"] = [answer]
    with pytest.raises(
        net.FetchError, match="an answer over the 99 bytes a fetch takes"
    ):
        fetch(URL, limit=99)
    assert answer.sent == 120 and answer.closed


def test_an_answer_can_be_as_large_as_a_fetch_takes(server):
    server["answers"] = [Answer(b"x" * 99)]
    assert net.get(URL, limit=99) == b"x" * 99


def test_a_download_over_the_size_a_fetch_takes_leaves_nothing(
    server, tmp_path, monkeypatch
):
    monkeypatch.setattr(net, "CHUNK", 40)
    server["answers"] = [Answer(b"x" * 1000, length=False)]
    with pytest.raises(
        net.FetchError, match="an answer over the 99 bytes a fetch takes"
    ):
        net.download(URL, tmp_path / "f", limit=99)
    assert list(tmp_path.iterdir()) == []


def test_a_list_that_unpacks_to_over_the_size_a_fetch_takes_leaves_nothing(
    server, tmp_path
):
    packed = gzip.compress(LIST)
    assert len(packed) < 1000 < len(LIST)
    server["answers"] = [Answer(packed, {"Content-Encoding": "gzip"})]
    with pytest.raises(
        net.FetchError,
        match="a list that unpacks to over the 1,000 bytes a fetch takes",
    ):
        net.fetch_new(URL, tmp_path / "list", never_kept, limit=1000)
    assert list(tmp_path.iterdir()) == []


def test_a_list_that_unpacks_far_past_its_limit_is_refused_having_unpacked_no_more(
    server, tmp_path, monkeypatch
):
    packer = zlib.compressobj(9, zlib.DEFLATED, 31)
    bomb = (
        b"".join(packer.compress(bytes(1 << 20)) for _v in range(64)) + packer.flush()
    )
    unpacked = []
    unpacker = zlib.decompressobj

    class Watched:
        def __init__(self, wbits: int):
            self.inner = unpacker(wbits)

        def decompress(self, data: bytes, max_length: int = 0) -> bytes:
            got = self.inner.decompress(data, max_length)
            unpacked.append(len(got))
            return got

        def __getattr__(self, name: str):
            return getattr(self.inner, name)

    monkeypatch.setattr(net.zlib, "decompressobj", Watched)
    server["answers"] = [Answer(bomb, {"Content-Encoding": "gzip"})]
    limit = 1 << 20
    with pytest.raises(
        net.FetchError, match="a list that unpacks to over the 1,048,576 bytes"
    ):
        net.fetch_new(URL, tmp_path / "list", never_kept, limit=limit)
    assert sum(unpacked) == limit + 1 and max(unpacked) <= net.CHUNK
    assert list(tmp_path.iterdir()) == []


def test_every_fetch_has_a_size_it_takes_at_most_and_a_time_it_waits():
    def default(fetch, name: str):
        return inspect.signature(fetch).parameters[name].default

    held, kept = (net.get, net.get_reply, net.get_once), (net.download, net.fetch_new)
    assert {default(fetch, "limit") for fetch in held} == {net.HELD}
    assert {default(fetch, "limit") for fetch in kept} == {net.KEPT}
    assert {default(fetch, "timeout") for fetch in held + kept} == {60}


class Trickling(Answer):
    """An answer sending a piece every so many seconds, by a clock it winds itself."""

    def __init__(self, body: bytes, piece: int, clock: list[float], every: float = 30):
        super().__init__(body)
        self.piece, self.clock, self.every = piece, clock, every

    def read1(self, size=-1):
        self.clock[0] += self.every
        return super().read1(self.piece)


@pytest.fixture
def clock(monkeypatch) -> list[float]:
    now = [0.0]
    monkeypatch.setattr(net.time, "monotonic", lambda: now[0])
    return now


def test_an_answer_that_trickles_in_is_given_up_on_once_its_time_is_spent(
    server, clock
):
    answer = Trickling(b"x" * 1000, 10, clock)
    server["answers"] = [answer]
    with pytest.raises(net.FetchError, match="too slow: 30 bytes in 90 seconds"):
        net.get(URL, timeout=60)
    assert answer.closed and server["sleeps"] == []


def test_a_byte_every_fifty_seconds_is_given_up_on_within_the_fetch_s_time(
    server, clock
):
    server["answers"] = [Trickling(b"x" * 1000, 1, clock, every=50)]
    with pytest.raises(net.FetchError, match="too slow: 2 bytes in 100 seconds"):
        net.get(URL, timeout=60)


def test_a_slow_download_leaves_nothing(server, clock, tmp_path):
    server["answers"] = [Trickling(b"x" * 1000, 10, clock)]
    with pytest.raises(net.FetchError, match="too slow"):
        net.download(URL, tmp_path / "f")
    assert list(tmp_path.iterdir()) == []


def test_a_large_answer_that_keeps_coming_has_longer_than_the_timeout(server, clock):
    body = b"x" * (4 << 20)
    server["answers"] = [Trickling(body, 1 << 20, clock)]
    assert net.get(URL, timeout=60) == body and clock[0] == 150


def test_an_answer_short_of_its_content_length_is_a_fetch_error(server):
    server["answers"] = [Answer(b"01234", {"Content-Length": "10"}) for _v in range(2)]
    for fetch in (net.get, net.get_once):
        with pytest.raises(net.FetchError, match="answer cut off after 5 of 10 bytes"):
            fetch(URL)
