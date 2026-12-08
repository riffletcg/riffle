"""Another collector's recorded exchanges, read in as captures."""

import gzip
import json
from datetime import timedelta
from pathlib import Path

from riffle import captures, exchanges
from riffle.captures import records
from riffle.common import hashing
from tests.providers import test_cardkingdom, test_mtgo, test_scryfall
from tests.providers.support import NOW, defined

URL = test_cardkingdom.URL
WHOLE = test_cardkingdom.WHOLE
PACKED = gzip.compress(WHOLE, mtime=0)
SENT = [["Accept-encoding", "gzip"], ["User-agent", "the earlier collector"]]
MINUTE = timedelta(minutes=1)


def record(
    folder: Path, source: str, at, url: str, status=200, body=b"", headers=(), **more
) -> Path:
    """Write one exchange the way the recorder does, and return its body file."""
    day = folder / source / f"{at:%Y-%m-%d}"
    day.mkdir(parents=True, exist_ok=True)
    path = day / f"{at:%H%M%S.%f}Z-0.body"
    path.write_bytes(body)
    kept = {
        "at": at.isoformat(),
        "request": {"method": "GET", "url": url, "headers": more.get("sent", SENT)},
        "url": more.get("answered_from", url),
        "status": status,
        "reason": more.get("reason", "OK"),
        "version": "HTTP/1.1",
        "headers": [list(pair) for pair in headers],
        "body": {
            "file": path.name,
            "size": len(body),
            "sha256": more.get("sha256", hashing.sha256(body)),
            "whole": more.get("whole", True),
        },
    }
    path.with_suffix(".json").write_text(json.dumps(kept))
    return path


def ingest(folder: Path, source: str, root: Path) -> captures.Ingested:
    return captures.ingest(defined(source), exchanges.read(folder / source), root=root)


def test_a_recorded_exchange_is_kept_as_the_exchange_that_was_served(tmp_path):
    headers = [
        ("Content-Type", "application/json"),
        ("Content-Encoding", "gzip"),
        ("ETag", '"v1"'),
    ]
    body = record(
        tmp_path / "kept", "cardkingdom", NOW, URL, body=PACKED, headers=headers
    )
    (recorded,) = exchanges.read(tmp_path / "kept" / "cardkingdom")

    done = ingest(tmp_path / "kept", "cardkingdom", tmp_path / "data")

    (capture,) = captures.captures("cardkingdom", root=tmp_path / "data")
    loaded = captures.load(capture, root=tmp_path / "data")
    assert (done.read, done.kept, done.attempts, done.outcomes) == (
        1,
        1,
        1,
        {"list": 1},
    )
    assert capture.sha256 == recorded.sha256 == hashing.sha256(PACKED), (
        "the digest is the recorder's"
    )
    assert loaded.body == body.read_bytes()
    assert (loaded.status_line, list(loaded.headers)) == ("HTTP/1.1 200 OK", headers)
    assert (capture.feed, capture.at, capture.capturer) == (
        "pricelist",
        NOW,
        "recorder",
    )
    assert capture.stamp == test_cardkingdom.MADE, (
        "the source's own reader gave the stamp"
    )
    file = tmp_path / "data" / capture.store / "warc" / capture.file
    asked = records.load(file, 0)
    assert asked.kind == records.REQUEST
    assert asked.status_line == "GET /api/v2/pricelist HTTP/1.1"
    assert list(asked.headers) == [tuple(pair) for pair in SENT], (
        "the request is the one that was sent"
    )
    (attempt,) = captures.attempts("cardkingdom", root=tmp_path / "data")
    assert attempt.detail == (
        "read in from the earlier collector's recorded exchange "
        "2026-12-02/120000.000000Z-0"
    )
    assert (attempt.started, attempt.record, attempt.capturer) == (
        NOW,
        capture.record,
        "recorder",
    )


def test_reading_the_same_exchanges_in_again_writes_nothing(tmp_path):
    record(tmp_path / "kept", "cardkingdom", NOW, URL, body=WHOLE)
    record(
        tmp_path / "kept",
        "cardkingdom",
        NOW + MINUTE,
        URL,
        status=304,
        reason="Not Modified",
    )
    first = ingest(tmp_path / "kept", "cardkingdom", tmp_path / "data")
    before = {
        path: path.read_bytes()
        for path in (tmp_path / "data").rglob("*")
        if path.is_file()
    }

    again = ingest(tmp_path / "kept", "cardkingdom", tmp_path / "data")

    assert (first.kept, first.attempts) == (1, 2)
    assert (again.read, again.kept, again.attempts, again.outcomes) == (2, 0, 0, {})
    assert {
        path: path.read_bytes()
        for path in (tmp_path / "data").rglob("*")
        if path.is_file()
    } == before


def test_each_recorded_answer_comes_to_the_outcome_the_loop_would_have_given_it(
    tmp_path,
):
    folder = tmp_path / "kept"
    record(folder, "cardkingdom", NOW, URL, body=WHOLE)
    record(folder, "cardkingdom", NOW + MINUTE, URL, body=WHOLE)
    record(
        folder, "cardkingdom", NOW + 2 * MINUTE, URL, status=304, reason="Not Modified"
    )
    record(
        folder,
        "cardkingdom",
        NOW + 3 * MINUTE,
        URL,
        429,
        b"slow",
        [("Retry-After", "120")],
        reason="Too Many",
    )
    record(folder, "cardkingdom", NOW + 4 * MINUTE, URL, body=WHOLE[:40], whole=False)
    record(
        folder, "cardkingdom", NOW + 5 * MINUTE, URL, 404, b"gone", reason="Not Found"
    )
    record(folder, "cardkingdom", NOW + 6 * MINUTE, URL, 503, b"busy", reason="Busy")

    done = ingest(folder, "cardkingdom", tmp_path / "data")

    attempts = captures.attempts("cardkingdom", root=tmp_path / "data")
    assert [attempt.outcome for attempt in attempts] == [
        "list",
        "unchanged",
        "not_modified",
        "throttled",
        "partial",
        "empty",
        "transport",
    ]
    assert done.kept == 2
    assert attempts[3].not_before == NOW + 3 * MINUTE + timedelta(seconds=120)
    assert attempts[4].detail.endswith(
        "; the recorded body stops short of the whole answer"
    )
    assert [
        c.kind for c in captures.captures("cardkingdom", root=tmp_path / "data")
    ] == [
        "response",
        "revisit",
    ]
    assert sorted(
        path.name for path in (tmp_path / "data" / "state" / "cardkingdom").iterdir()
    ) == ["lock"], "the collector's state is left alone"


def test_an_address_that_is_no_feed_of_the_source_is_kept_and_told_apart(tmp_path):
    other = "https://api.cardkingdom.com/api/v2/other?page=2"
    record(
        tmp_path / "kept",
        "cardkingdom",
        NOW,
        other,
        body=b"something",
        answered_from=other + "&x=1",
    )

    done = ingest(tmp_path / "kept", "cardkingdom", tmp_path / "data")

    (capture,) = captures.captures("cardkingdom", root=tmp_path / "data")
    (attempt,) = captures.attempts("cardkingdom", root=tmp_path / "data")
    assert done.unnamed == [other]
    assert capture.feed == "unnamed/api.cardkingdom.com/api/v2/other?page=2"
    assert f"answered from {other}&x=1" in attempt.detail


def test_a_body_that_is_not_the_one_the_recorder_wrote_is_refused(tmp_path):
    record(tmp_path / "kept", "cardkingdom", NOW, URL, body=WHOLE, sha256="0" * 64)

    done = ingest(tmp_path / "kept", "cardkingdom", tmp_path / "data")

    assert done.refused == [
        f"2026-12-02/120000.000000Z-0: the body is not the {len(WHOLE)} bytes the "
        "recorder wrote"
    ]
    assert (done.kept, done.attempts) == (0, 0)
    assert captures.captures("cardkingdom", root=tmp_path / "data") == []


def test_a_feed_named_by_a_kept_feed_is_known_once_that_one_is_read_in(tmp_path):
    folder = tmp_path / "kept"
    record(folder, "scryfall", NOW, test_scryfall.INDEX_URL, body=test_scryfall.index())
    record(
        folder,
        "scryfall",
        NOW + MINUTE,
        test_scryfall.FILE_URL,
        body=test_scryfall.WHOLE,
    )

    done = ingest(folder, "scryfall", tmp_path / "data")

    assert done.unnamed == []
    assert {
        capture.feed
        for capture in captures.captures("scryfall", root=tmp_path / "data")
    } == {
        "bulk-data",
        test_scryfall.BULK,
    }


def test_a_queue_sources_pages_are_named_and_read_by_its_provider(tmp_path):
    folder = tmp_path / "kept"
    league = test_mtgo.ITEM.url
    record(folder, "mtgo", NOW, test_mtgo.DECEMBER, body=test_mtgo.INDEX)
    record(folder, "mtgo", NOW + MINUTE, league, body=test_mtgo.BARE)
    record(folder, "mtgo", NOW + 2 * MINUTE, league, body=test_mtgo.WHOLE)

    ingest(folder, "mtgo", tmp_path / "data")

    attempts = captures.attempts("mtgo", root=tmp_path / "data")
    assert [(attempt.feed, attempt.outcome) for attempt in attempts] == [
        ("index/2026-12", "list"),
        (f"events/{test_mtgo.LEAGUE}", "partial"),
        (f"events/{test_mtgo.LEAGUE}", "list"),
    ]
    assert "the page came without its deck lists" in attempts[1].detail
