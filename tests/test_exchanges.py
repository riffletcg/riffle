"""riffle.exchanges: what a source serves, kept as served.

A run is fetched again from that alone.
"""

import gzip
import hashlib
import io
from datetime import UTC, datetime
from pathlib import Path

import pytest

from riffle import exchanges, net
from tests.conftest import Served, serve

LIST = (
    b'{"meta": {"as_of": "2026-09-29T06:36:03Z"}, "data": ['
    + b'{"a": 1},' * 3000
    + b'{"a": 2}]}'
)
PACKED = gzip.compress(LIST, mtime=0)
URL = "https://example.test/lists/"
# What the source serves at each address under URL: a status line, headers, and a body.
SERVED = {
    "new": (
        200,
        "OK",
        [
            ("Content-Type", "application/json"),
            ("Content-Encoding", "gzip"),
            ("Content-Length", str(len(PACKED))),
            ("ETag", '"v1"'),
            ("Set-Cookie", "a=1"),
            ("Set-Cookie", "b=2"),
        ],
        PACKED,
    ),
    "same": (
        304,
        "Not Modified",
        [("ETag", '"v1"'), ("Cache-Control", "max-age=60")],
        b"",
    ),
    "gone": (
        404,
        "Not Found",
        [("Content-Type", "text/html"), ("Content-Length", "9")],
        b"not here\n",
    ),
}
GOT = [
    net.Fetched(
        "new",
        LIST[: net.HEAD],
        '"v1"',
        len(LIST),
        headers=tuple(SERVED["new"][2]),
        unpacked="gzip",
    ),
    net.Fetched("unchanged", b"", '"v1"', headers=tuple(SERVED["same"][2])),
    None,
]


def source(req) -> Served:
    return Served(*SERVED[req.full_url.removeprefix(URL)])


def never_kept(head: bytes) -> bool:
    return False


def fetch(folder: Path) -> list[net.Fetched | None]:
    """A collector's run: a new list, the same list again, and one that's gone.

    The same list is asked for again by its ETag.
    """
    return [
        net.fetch_new(URL + "new", folder / "new", never_kept),
        net.fetch_new(URL + "same", folder / "same", never_kept, etag='"v1"'),
        net.fetch_new(URL + "gone", folder / "gone", never_kept),
    ]


@pytest.fixture
def kept(monkeypatch, tmp_path) -> list[exchanges.Exchange]:
    """A run's exchanges, recorded in tmp_path/kept, its files in tmp_path/first."""
    serve(monkeypatch, source)
    with exchanges.recording(tmp_path / "kept", "store") as lost:
        assert fetch(tmp_path / "first") == GOT
    assert lost == []
    return list(exchanges.read(tmp_path / "kept" / "store"))


def test_each_answer_is_kept_with_its_status_line_its_headers_and_its_body_as_served(
    kept,
):
    for exchange, (name, (status, reason, headers, body)) in zip(
        kept, SERVED.items(), strict=True
    ):
        assert (exchange.method, exchange.asked, exchange.url) == (
            "GET",
            URL + name,
            URL + name,
        )
        assert (exchange.status, exchange.reason, exchange.version) == (
            status,
            reason,
            "HTTP/1.1",
        )
        assert exchange.headers == headers
        assert exchange.body.read_bytes() == body and exchange.whole
        assert (exchange.size, exchange.sha256) == (
            len(body),
            hashlib.sha256(body).hexdigest(),
        )
    assert kept[1].sent == [
        ("User-agent", net.USER_AGENT),
        ("Accept", "*/*"),
        ("Accept-encoding", "gzip"),
        ("If-none-match", '"v1"'),
    ]


def test_a_body_served_gzipped_is_kept_gzipped_while_the_collector_s_copy_is_unpacked(
    kept, tmp_path
):
    served = hashlib.sha256(PACKED).hexdigest()
    assert (
        kept[0].sha256
        == served
        == hashlib.sha256(kept[0].body.read_bytes()).hexdigest()
    )
    assert (tmp_path / "first" / "new").read_bytes() == LIST != PACKED


def test_a_run_fetched_again_from_its_kept_exchanges_alone_gets_the_same(
    kept, monkeypatch, tmp_path
):
    left = iter(kept)

    def again(req) -> Served:
        exchange = next(left)
        asked = (req.get_method(), req.full_url, req.header_items())
        assert asked == (exchange.method, exchange.asked, exchange.sent)
        return Served(
            exchange.status,
            exchange.reason,
            exchange.headers,
            exchange.body.read_bytes(),
        )

    serve(monkeypatch, again)
    assert [exchange.status for exchange in kept] == [200, 304, 404]
    assert fetch(tmp_path / "again") == GOT and next(left, None) is None
    assert [path.name for path in (tmp_path / "again").iterdir()] == ["new"]
    assert (tmp_path / "again" / "new").read_bytes() == (
        tmp_path / "first" / "new"
    ).read_bytes()


def test_an_answer_that_stops_short_is_kept_as_far_as_it_came_and_marked_so(
    monkeypatch, tmp_path
):
    serve(
        monkeypatch,
        lambda req: Served(200, "OK", [("Content-Length", str(len(LIST) + 1))], LIST),
    )
    with exchanges.recording(tmp_path, "store"):
        assert (
            net.fetch_new(URL, tmp_path / "list", lambda head: True).status == "known"
        )
        with pytest.raises(net.FetchError, match="cut off"):
            net.get(URL)
    hung_up_on, cut_off = exchanges.read(tmp_path / "store")
    assert hung_up_on.body.read_bytes() == LIST[: net.HEAD] and not hung_up_on.whole
    assert cut_off.body.read_bytes() == LIST and not cut_off.whole


def test_answers_of_one_instant_are_told_apart_and_read_in_the_order_they_came(
    monkeypatch, tmp_path
):
    at = datetime(2026, 9, 29, 6, 36, 3, 250000, tzinfo=UTC)
    monkeypatch.setattr(exchanges.times, "now", lambda: at)
    serve(monkeypatch, lambda req: Served(200, "OK", [], req.full_url.encode()))
    with exchanges.recording(tmp_path, "store"):
        for n in range(11):
            net.get(f"{URL}{n}")
    kept = list(exchanges.read(tmp_path / "store"))
    assert [exchange.asked for exchange in kept] == [f"{URL}{n}" for n in range(11)]
    assert {exchange.at for exchange in kept} == {at}
    assert kept[10].body == tmp_path / "store" / "2026-09-29" / "063603.250000Z-10.body"
    assert kept[10].body.with_suffix(".json").exists()


def test_nothing_is_kept_without_a_folder_or_outside_a_recording(monkeypatch, tmp_path):
    serve(monkeypatch, source)
    with exchanges.recording(None, "store") as lost:
        assert fetch(tmp_path / "first") == GOT
    with exchanges.recording(tmp_path / "kept", "store"):
        pass
    assert fetch(tmp_path / "second") == GOT
    assert lost == [] and not (tmp_path / "kept").exists()


def test_a_folder_that_can_t_be_made_loses_the_exchanges_not_the_fetch(
    monkeypatch, tmp_path
):
    serve(monkeypatch, source)
    (tmp_path / "kept").write_text("a file where the folder should be")
    with exchanges.recording(tmp_path / "kept", "store") as lost:
        assert fetch(tmp_path / "first") == GOT
    assert [line.split(": ")[0] for line in lost] == [URL + name for name in SERVED]


def full(*args, **kwargs):
    raise OSError(28, "No space left on device")


def test_a_body_that_can_t_be_written_loses_the_exchange_not_the_fetch(
    monkeypatch, tmp_path
):
    class Full(io.BytesIO):
        name = str(tmp_path / "full.body")
        write = full

    monkeypatch.setattr(exchanges, "_claim", lambda day, at: Full())
    monkeypatch.setattr(net, "CHUNK", 4)
    serve(monkeypatch, source)
    with exchanges.recording(tmp_path / "kept", "store") as lost:
        assert fetch(tmp_path / "first") == GOT
    # Once each for the two answers with a body, however many pieces it came in.
    assert lost == ["full.body: [Errno 28] No space left on device"] * 2


def test_a_record_that_can_t_be_written_loses_the_exchange_not_the_fetch(
    monkeypatch, tmp_path
):
    monkeypatch.setattr(exchanges.files, "replacing", full)
    serve(monkeypatch, source)
    with exchanges.recording(tmp_path / "kept", "store") as lost:
        assert fetch(tmp_path / "first") == GOT
    assert len(lost) == 3 and {line.split(": ", 1)[1] for line in lost} == {
        "[Errno 28] No space left on device"
    }
    assert list(exchanges.read(tmp_path / "kept" / "store")) == []
