"""riffle.net against a fake urlopen: retries, rate limits, 404s, streamed downloads, and the
bounds on a fetch's time and size."""

import gzip
import http.client
import inspect
import io
import urllib.error
from datetime import UTC, datetime, timedelta

import pytest

from riffle import net
from tests.conftest import network

NOW = datetime(2026, 9, 21, 12, 0, tzinfo=UTC)


class Resp(io.BytesIO):
    """A response: readable as its bytes arrive (read1), usable in `with`, with headers."""

    def __init__(self, body: bytes, length: bool = True):
        super().__init__(body)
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
        if isinstance(answer, BaseException):
            raise answer
        return answer

    monkeypatch.setattr(net.urllib.request, "urlopen", urlopen)
    monkeypatch.setattr(net.time, "sleep", state["sleeps"].append)
    monkeypatch.setattr(net.times, "now", lambda: NOW)
    return state


def test_every_request_identifies_the_tool(server):
    server["answers"] = [Resp(b"ok")]
    net.get("https://example.test", accept="application/json")
    req = server["requests"][0]
    ua = req.get_header("User-agent")
    assert ua.startswith("riffle/") and "github.com/keltzbm/riffle" in ua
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
    server["answers"] = [OSError(65, "No route to host"), OSError(65, "No route to host"), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    server["answers"] = [ConnectionRefusedError()] * 3
    with pytest.raises(net.NoAnswer, match=r"no answer after 3 tries \(ConnectionRefusedError\)"):
        net.get("https://example.test")


def test_rate_limit_waits_for_retry_after(server):
    server["answers"] = [http_error(429, retry_after="7"), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [7.0]


def test_rate_limit_waits_until_the_date_retry_after_names(server):
    server["answers"] = [http_error(429, retry_after="Mon, 21 Sep 2026 12:01:30 GMT"), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [90.0]


def test_rate_limit_without_retry_after_uses_the_backoff(server):
    server["answers"] = [http_error(429), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"
    assert server["sleeps"] == [2.0]


@pytest.mark.parametrize(
    ("value", "until"),
    [
        ("301", "2026-09-21 12:05 UTC"),
        ("Mon, 21 Sep 2026 14:00:00 GMT", "2026-09-21 14:00 UTC"),
        ("80000000000000", "9999-12-31 23:59 UTC"),
    ],
    ids=["seconds", "a date", "seconds past the last year there is"],
)
def test_a_wait_longer_than_a_fetch_has_patience_for_fails_naming_the_time(server, value, until):
    server["answers"] = [http_error(503, retry_after=value), Resp(b"ok")]
    with pytest.raises(net.FetchError, match=f"HTTP 503, and asked to wait until {until}"):
        net.get("https://example.test")
    assert server["sleeps"] == [] and len(server["requests"]) == 1


def test_a_host_that_asked_for_a_long_wait_is_asked_nothing_until_it_is_over(server, monkeypatch, tmp_path):
    server["answers"] = [
        http_error(429, retry_after="Mon, 21 Sep 2026 14:00:00 GMT"),
        Resp(b"ok"),
        Resp(b"ok"),
    ]
    with pytest.raises(net.FetchError, match="HTTP 429"):
        net.get("https://example.test/a")
    kept = net.not_before_path("https://example.test/b")
    assert kept.read_text() == "2026-09-21T14:00:00+00:00\n" and kept.name == "example.test"
    for fetch in (
        lambda: net.get("https://example.test/b"),
        lambda: net.download("https://example.test/c", tmp_path / "c"),
        lambda: net.fetch_new("https://example.test/d", tmp_path / "d", never_kept),
    ):
        with pytest.raises(
            net.FetchError, match="not asked: example.test asked to wait until 2026-09-21 14:00"
        ):
            fetch()
    assert len(server["requests"]) == 1 and list(tmp_path.iterdir()) == []
    # Another host is asked as ever, and this one again once the time has come.
    assert net.get("https://other.test/a") == b"ok"
    monkeypatch.setattr(net.times, "now", lambda: NOW + timedelta(hours=2))
    assert net.get("https://example.test/b") == b"ok" and not kept.exists()


def test_a_wait_that_can_t_be_read_back_holds_nothing_up(server):
    kept = net.not_before_path("https://example.test")
    kept.parent.mkdir(parents=True)
    for written in ("soon", "2026-09-21T14:00:00"):
        kept.write_text(written)
        server["answers"] = [Resp(b"ok")]
        assert net.get("https://example.test") == b"ok"


def test_how_long_a_retry_after_asks_for():
    assert net.retry_after("120", NOW) == timedelta(minutes=2)
    assert net.retry_after("Mon, 21 Sep 2026 14:00:00 GMT", NOW) == timedelta(hours=2)
    # The last is a date with no zone.
    for value in (None, "soon", "inf", "Mon, 21 Sep 2026 14:00:00 -0000"):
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


def test_download_streams_in_chunks_and_reports_progress(server, tmp_path, monkeypatch):
    monkeypatch.setattr(net, "CHUNK", 4)
    server["answers"] = [Resp(b"0123456789")]
    seen = []
    dest = tmp_path / "sub" / "file.bin"
    assert net.download("https://example.test", dest, progress=lambda d, t: seen.append((d, t))) == 10
    assert dest.read_bytes() == b"0123456789"
    assert seen == [(4, 10), (8, 10), (10, 10)]
    assert not (tmp_path / "sub" / "file.bin.part").exists()


def test_download_without_content_length_reports_unknown_total(server, tmp_path):
    server["answers"] = [Resp(b"abc", length=False)]
    seen = []
    net.download("https://example.test", tmp_path / "f", progress=lambda d, t: seen.append(t))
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


def test_cancelled_download_preserves_the_old_file_and_removes_the_partial(server, tmp_path):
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
    with pytest.raises(net.FetchError, match=r"interrupted after 0 bytes \(IncompleteRead\(3 bytes read"):
        net.download("https://example.test", tmp_path / "f")
    assert list(tmp_path.iterdir()) == []


def test_a_download_short_of_its_content_length_is_kept_nowhere(server, tmp_path):
    short = Resp(b"01234")
    short.headers = {"Content-Length": "10"}  # the server promised 10 bytes and closed after 5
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


def test_a_timeout_mid_read_is_a_fetch_error(server):
    class Stalled(Resp):
        def read1(self, n=-1):
            raise TimeoutError("timed out")

    server["answers"] = [Stalled(b"")]
    with pytest.raises(net.FetchError, match=r"answer broke off while reading \(timed out\)") as e:
        net.get("https://example.test")
    assert not isinstance(e.value, net.NoAnswer)  # it answered; only this answer is lost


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
    assert net.download("https://example.test", tmp_path / "f", missing=(403, 404)) is None
    server["answers"] = [http_error(403)]
    with pytest.raises(net.FetchError, match="HTTP 403"):
        net.download("https://example.test", tmp_path / "f")  # 404 only, unless the caller says
    assert list(tmp_path.iterdir()) == []


class Answered(Resp):
    """A response that says where it came from, as urlopen's do after a redirect."""

    def __init__(self, body: bytes, url: str, status: int = 200):
        super().__init__(body)
        self.status, self.url = status, url

    def geturl(self) -> str:
        return self.url


def test_get_once_is_one_request_and_any_status_is_an_answer(server):
    server["answers"] = [Answered(b"page", "https://example.test/moved"), http_error(503), http_error(404)]
    first = net.get_once("https://example.test/asked", accept="text/html")
    assert (first.status, first.url, first.body) == (200, "https://example.test/moved", b"page")
    assert net.get_once("https://example.test/asked").status == 503
    assert net.get_once("https://example.test/asked").status == 404
    assert len(server["requests"]) == 3 and server["sleeps"] == []  # no retries, no waits
    assert server["requests"][0].get_header("Accept") == "text/html"


def test_get_once_carries_a_retry_after(server):
    asked = Answered(b"page", "https://example.test/asked")
    asked.headers["Retry-After"] = "120"
    server["answers"] = [asked, http_error(429, "Mon, 21 Sep 2026 14:00:00 GMT"), http_error(503)]
    assert net.get_once("https://example.test/asked").retry_after == "120"
    assert net.get_once("https://example.test/asked").retry_after == "Mon, 21 Sep 2026 14:00:00 GMT"
    assert net.get_once("https://example.test/asked").retry_after is None


def test_get_once_with_no_answer_is_a_fetch_error(server):
    server["answers"] = [TimeoutError("timed out")]
    with pytest.raises(net.FetchError, match="timed out"):
        net.get_once("https://example.test")


@pytest.mark.parametrize("value", ["-5", "0", "nan", "inf", "soon", "Mon, 21 Sep 2026 11:59:00 GMT"])
def test_a_retry_after_that_asks_for_no_wait_gets_the_backoff(server, value):
    server["answers"] = [http_error(503, retry_after=value), Resp(b"ok")]
    assert net.get("https://example.test") == b"ok"  # time.sleep would raise on -5 or nan
    assert server["sleeps"] == [2.0]


def test_the_network_is_up_when_any_host_answers(monkeypatch):
    tried = network(monkeypatch, up_after=0, down=("api.scryfall.com",))
    assert net.wait_online("api.scryfall.com", "mtgjson.com", "tcgcsv.com") is not None
    assert [host for host, _v in tried] == ["api.scryfall.com", "mtgjson.com"]


# ---- fetch_new: a list that may be one already kept --------------------------------------------

LIST = b'{"meta": {"as_of": "2026-09-29T06:36:03Z"}, "data": [' + b'{"a": 1},' * 3000 + b'{"a": 2}]}'
URL = "https://example.test/list"


class Answer(Resp):
    """A 200 with the headers a store sends."""

    def __init__(self, body: bytes, headers: dict[str, str] | None = None, length: bool = True):
        super().__init__(body, length)
        self.status = 200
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
    assert req.get_header("Accept-encoding") == "gzip" and req.get_header("If-none-match") == '"v1"'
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
    assert got == net.Fetched("known", LIST[: net.HEAD], '"v2"')
    assert seen == [LIST[: net.HEAD]] and answer.closed and answer.sent == net.HEAD < len(LIST)
    assert list(tmp_path.iterdir()) == []


def test_a_new_list_sent_gzipped_is_kept_unpacked(server, tmp_path):
    server["answers"] = [Answer(gzip.compress(LIST), {"Content-Encoding": "gzip", "ETag": '"v3"'})]
    progress = []
    got = net.fetch_new(
        URL, tmp_path / "list", never_kept, progress=lambda done, total: progress.append((done, total))
    )
    assert got == net.Fetched("new", LIST[: net.HEAD], '"v3"', len(LIST))
    assert (tmp_path / "list").read_bytes() == LIST and progress[-1] == (len(LIST), None)


def test_a_new_list_sent_plain_is_kept_as_sent(server, tmp_path):
    server["answers"] = [Answer(LIST)]
    progress = []
    got = net.fetch_new(
        URL, tmp_path / "list", never_kept, progress=lambda done, total: progress.append(done)
    )
    assert got == net.Fetched("new", LIST[: net.HEAD], None, len(LIST))
    assert (tmp_path / "list").read_bytes() == LIST and progress == [net.HEAD, len(LIST)]


def test_a_list_found_carries_its_last_modified_in_utc(server, tmp_path):
    stamp = {"Last-Modified": "Tue, 29 Sep 2026 06:12:38 GMT"}
    server["answers"] = [Answer(LIST, stamp), Answer(LIST, stamp)]
    new = net.fetch_new(URL, tmp_path / "list", never_kept)
    known = net.fetch_new(URL, tmp_path / "other", lambda head: True)
    at = datetime(2026, 9, 29, 6, 12, 38, tzinfo=UTC)
    assert new is not None and new.modified == at
    assert known is not None and known.modified == at


@pytest.mark.parametrize(
    ("value", "at"),
    [
        ("Tue, 29 Sep 2026 06:12:38 GMT", datetime(2026, 9, 29, 6, 12, 38, tzinfo=UTC)),
        ("Tue, 29 Sep 2026 08:12:38 +0200", datetime(2026, 9, 29, 6, 12, 38, tzinfo=UTC)),
        ("Tue, 29 Sep 2026 06:12:38 -0000", datetime(2026, 9, 29, 6, 12, 38, tzinfo=UTC)),
        ("yesterday", None),
        ("", None),
        (None, None),
    ],
)
def test_an_http_date_is_read_in_utc_or_not_at_all(value, at):
    assert net.http_time(value) == at


def test_a_gzip_list_that_never_ends_is_cut_off(server, tmp_path):
    server["answers"] = [Answer(gzip.compress(LIST)[:-20], {"Content-Encoding": "gzip"}, length=False)]
    with pytest.raises(net.FetchError, match="download cut off after"):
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


# ---- the bounds on a fetch: its size and its time ----------------------------------------------


def test_an_answer_that_says_it_is_over_the_size_a_fetch_takes_is_refused_unread(server):
    answer = Answer(b"x" * 100)
    server["answers"] = [answer]
    with pytest.raises(net.FetchError, match="an answer of 100 bytes, over the 99 a fetch takes"):
        net.get(URL, limit=99)
    assert answer.sent == 0 and answer.closed and server["sleeps"] == []


@pytest.mark.parametrize("fetch", [net.get, net.get_reply, net.get_once])
def test_an_answer_that_runs_over_the_size_a_fetch_takes_is_given_up_on(server, monkeypatch, fetch):
    monkeypatch.setattr(net, "CHUNK", 40)
    answer = Answer(b"x" * 1000, length=False)
    server["answers"] = [answer]
    with pytest.raises(net.FetchError, match="an answer over the 99 bytes a fetch takes"):
        fetch(URL, limit=99)
    assert answer.sent == 120 and answer.closed


def test_an_answer_can_be_as_large_as_a_fetch_takes(server):
    server["answers"] = [Answer(b"x" * 99)]
    assert net.get(URL, limit=99) == b"x" * 99


def test_a_download_over_the_size_a_fetch_takes_leaves_nothing(server, tmp_path, monkeypatch):
    monkeypatch.setattr(net, "CHUNK", 40)
    server["answers"] = [Answer(b"x" * 1000, length=False)]
    with pytest.raises(net.FetchError, match="an answer over the 99 bytes a fetch takes"):
        net.download(URL, tmp_path / "f", limit=99)
    assert list(tmp_path.iterdir()) == []


def test_a_list_that_unpacks_to_over_the_size_a_fetch_takes_leaves_nothing(server, tmp_path):
    packed = gzip.compress(LIST)
    assert len(packed) < 1000 < len(LIST)
    server["answers"] = [Answer(packed, {"Content-Encoding": "gzip"})]
    with pytest.raises(net.FetchError, match="a list that unpacks to over the 1,000 bytes a fetch takes"):
        net.fetch_new(URL, tmp_path / "list", never_kept, limit=1000)
    assert list(tmp_path.iterdir()) == []


def test_every_fetch_has_a_size_it_takes_at_most_and_a_time_it_waits():
    def default(fetch, name: str):
        return inspect.signature(fetch).parameters[name].default

    held, kept = (net.get, net.get_reply, net.get_once), (net.download, net.fetch_new)
    assert {default(fetch, "limit") for fetch in held} == {net.HELD}
    assert {default(fetch, "limit") for fetch in kept} == {net.KEPT}
    assert {default(fetch, "timeout") for fetch in held + kept} == {60}


class Trickling(Answer):
    """An answer that sends a piece every half minute, by a clock it winds itself."""

    def __init__(self, body: bytes, piece: int, clock: list[float]):
        super().__init__(body)
        self.piece, self.clock = piece, clock

    def read1(self, size=-1):
        self.clock[0] += 30
        return super().read1(self.piece)


@pytest.fixture
def clock(monkeypatch) -> list[float]:
    now = [0.0]
    monkeypatch.setattr(net.time, "monotonic", lambda: now[0])
    return now


def test_an_answer_that_trickles_in_is_given_up_on_once_its_time_is_spent(server, clock):
    answer = Trickling(b"x" * 1000, 10, clock)
    server["answers"] = [answer]
    with pytest.raises(net.FetchError, match="too slow: 30 bytes in 90 seconds"):
        net.get(URL, timeout=60)
    assert answer.closed and server["sleeps"] == []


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
