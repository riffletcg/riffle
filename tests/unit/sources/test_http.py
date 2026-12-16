import gzip
from datetime import UTC, datetime

import httpx
import pytest

from riffle.sources.http import (
    CONTACT,
    WITHHELD,
    Client,
    Undecodable,
    decoded,
    describe,
)
from tests.providers.support import served

URL = "https://example.test/list"
NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)


def client(handler, **limits) -> Client:
    return Client(
        ["example.test"],
        transport=httpx.MockTransport(handler),
        clock=lambda: NOW,
        **limits,
    )


def test_an_exchange_holds_the_request_sent_and_the_answer_as_it_came():
    packed = gzip.compress(b'{"data": [1]}')

    def handler(request):
        return served(200, packed, {"ETag": '"a"', "Content-Encoding": "gzip"})

    exchange = client(handler).ask(URL, accept="application/json", max_bytes=1000)

    assert exchange.status_line == "HTTP/1.1 200 OK"
    assert exchange.body == packed, "the body is as received, before content decoding"
    assert exchange.header("etag") == '"a"'
    sent = {name.lower(): value for name, value in exchange.request.headers}
    assert sent["accept"] == "application/json"
    assert CONTACT in sent["user-agent"], (
        "every request says who asks and where to reach them"
    )
    assert decoded(exchange, 1000) == b'{"data": [1]}'


def test_a_credential_is_sent_and_the_request_handed_back_holds_none():
    sent = []

    def handler(request):
        sent.append(request.headers["Authorization"])
        return served(200, b"{}")

    exchange = client(handler).ask(
        URL, headers={"Authorization": "Bearer secret"}, max_bytes=1000
    )

    assert sent == ["Bearer secret"]
    assert ("Authorization", WITHHELD) in exchange.request.headers
    assert "secret" not in str(exchange.request)


def test_a_redirect_is_an_answer_and_is_not_followed():
    asked = []

    def handler(request):
        asked.append(str(request.url))
        return served(302, b"", {"Location": "https://elsewhere.test/"})

    asks = client(handler)
    exchange = asks.ask(URL, max_bytes=1000)

    assert exchange.status == 302
    assert asked == [URL]
    assert [sent.status for sent in asks.sent] == [302]


def test_a_request_the_callers_rule_refuses_is_never_sent_and_says_why():
    def handler(request):
        raise AssertionError("nothing may be sent")

    asks = client(
        handler, permit=lambda url: "robots.txt disallows it" if url == URL else ""
    )
    exchange = asks.ask(URL, max_bytes=1000)

    assert exchange.refused == "robots.txt disallows it"
    assert asks.sent == []


@pytest.mark.parametrize(
    "url", ["https://elsewhere.test/x", "http://example.test/list", "not a url"]
)
def test_a_request_to_a_host_the_source_does_not_name_or_without_tls_is_never_sent(url):
    def handler(request):
        raise AssertionError("nothing may be sent")

    asks = client(handler)
    exchange = asks.ask(url, max_bytes=1000)

    assert exchange.refused
    assert exchange.status is None
    assert asks.sent == []


def test_a_failed_connection_is_an_exchange_that_says_why_and_still_counts_as_sent():
    def handler(request):
        raise httpx.ConnectError("the name does not resolve")

    asks = client(handler)
    exchange = asks.ask(URL, max_bytes=1000)

    assert exchange.status is None
    assert exchange.error == "the name does not resolve"
    assert [sent.status for sent in asks.sent] == [None]


def test_a_body_past_the_size_limit_is_cut_and_says_so():
    exchange = client(lambda request: served(200, b"x" * 5000)).ask(URL, max_bytes=1000)

    assert len(exchange.body) == 1000
    assert "limit of 1,000 bytes" in exchange.cut


def test_a_body_shorter_than_its_stated_length_is_cut():
    class Short(httpx.SyncByteStream):
        def __iter__(self):
            yield b"half"

    def handler(request):
        return httpx.Response(200, headers={"Content-Length": "8"}, stream=Short())

    exchange = client(handler).ask(URL, max_bytes=1000)

    assert exchange.body == b"half"
    assert "short of the 8" in exchange.cut


def test_a_fetch_that_runs_past_its_deadline_is_cut():
    class Slow(httpx.SyncByteStream):
        def __iter__(self):
            yield b"a"
            yield b"b"

    exchange = client(
        lambda request: httpx.Response(200, stream=Slow()), deadline=-1.0
    ).ask(URL, max_bytes=10)

    assert "took longer" in exchange.cut


def test_asking_for_a_head_hangs_up_after_that_many_bytes():
    exchange = client(lambda request: served(200, b"x" * 9000)).ask(
        URL, max_bytes=10_000, head=4096
    )

    assert len(exchange.body) == 4096
    assert "as asked" in exchange.cut


def exchange_with(body: bytes, encoding: str = "gzip"):
    return client(
        lambda request: served(200, body, {"Content-Encoding": encoding})
    ).ask(URL, max_bytes=1 << 20)


def test_a_body_that_unpacks_past_its_limit_is_refused_without_unpacking_it_all():
    bomb = gzip.compress(b"\0" * (1 << 20))

    with pytest.raises(Undecodable, match="past the limit"):
        decoded(exchange_with(bomb), 1000)


def test_a_gzip_body_cut_short_is_refused_and_its_start_is_still_readable_on_request():
    whole = gzip.compress(
        b'{"meta": {"created_at": "2026-12-02 03:00:00"}, "data": [' + b"1," * 5000
    )
    cut = exchange_with(whole[: len(whole) // 2])

    with pytest.raises(Undecodable, match="ends before"):
        decoded(cut, 1 << 20)
    assert decoded(cut, 4096, partial=True).startswith(b'{"meta"')


def test_every_member_of_a_gzip_body_is_unpacked():
    assert (
        decoded(exchange_with(gzip.compress(b"one,") + gzip.compress(b"two")), 100)
        == b"one,two"
    )


def test_a_gzip_body_with_anything_after_its_last_member_is_refused():
    with pytest.raises(Undecodable, match="not whole gzip"):
        decoded(exchange_with(gzip.compress(b"one") + b"trailing junk"), 100)


def test_an_encoding_that_was_not_asked_for_is_refused():
    with pytest.raises(Undecodable, match="br"):
        decoded(exchange_with(b"...", "br"), 100)


def test_an_answer_that_breaks_off_mid_body_is_cut_and_keeps_what_came():
    class Broken(httpx.SyncByteStream):
        def __iter__(self):
            yield b"first part"
            raise httpx.ReadError("connection reset by peer")

    exchange = client(lambda request: httpx.Response(200, stream=Broken())).ask(
        URL, max_bytes=1000
    )

    assert exchange.status == 200
    assert exchange.body == b"first part"
    assert (
        exchange.cut == "the answer broke off after 10 bytes (connection reset by peer)"
    )


def test_a_failure_is_named_by_its_message_or_by_its_kind_when_it_has_none():
    assert describe(OSError("disk full")) == "disk full"
    assert describe(TimeoutError()) == "TimeoutError"
