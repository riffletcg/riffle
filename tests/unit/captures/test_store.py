"""The writer and the reader: what a capture is on disk, and what reads back."""

import gzip
import json
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from random import Random

import pytest

from riffle import captures
from riffle.captures import places, records
from riffle.captures.reading import View, unpacked
from riffle.captures.writing import COLLECTOR, MIGRATION, Writer, aside, record_files
from riffle.common import files, hashing
from riffle.common.errors import Locked, Unreadable
from riffle.sources.contract import Fetched, Outcome, Request, Stamp
from tests.providers.support import NOW
from tests.unit.captures.support import fetched

URL = "https://lists.example/prices"
HOUR = timedelta(hours=1)
MADE = NOW - HOUR


def writer(
    root, source="example", into=places.PUBLIC, capturer=COLLECTOR, **more
) -> Writer:
    return Writer(files.layout(root), source, into, capturer, **more)


def keep(root, body=b'{"a": 1}', at=NOW, feed="prices", made=MADE, headers=(), **more):
    with writer(root, **more) as held:
        return held.exchange(
            feed, fetched(URL, body, made, headers), at, at + timedelta(seconds=2)
        )


def test_a_capture_is_named_by_its_source_feed_stamp_and_sha256_and_filed_by_month(
    tmp_path,
):
    written = keep(
        tmp_path, headers=[("Content-Type", "application/json"), ("ETag", '"v1"')]
    )

    capture = written.capture
    assert capture.identity == ("example", "prices", MADE, hashing.sha256(b'{"a": 1}'))
    assert (capture.kind, capture.status, capture.mime, capture.capturer) == (
        records.RESPONSE,
        200,
        "application/json",
        COLLECTOR,
    )
    assert (capture.at, capture.basis, capture.url) == (NOW, "fetched", URL)
    assert capture.file == "example/2026/12/example-20261202T120000Z-0.warc.gz"
    assert (tmp_path / "captures" / "warc" / capture.file).is_file()
    assert (tmp_path / "captures" / "layout_version").read_text() == "2\n"
    assert (
        tmp_path / "captures" / "index" / "example" / "2026" / "12.journal"
    ).read_text().count("\n") == 1


def test_the_record_holds_the_whole_exchange_and_reads_back_as_served(tmp_path):
    packed = gzip.compress(b'{"a": 1}', mtime=0)
    headers = [
        ("Content-Encoding", "gzip"),
        ("Set-Cookie", "a=1"),
        ("Set-Cookie", "b=2"),
    ]

    capture = keep(tmp_path, packed, headers=headers).capture

    loaded = captures.load(capture, root=tmp_path)
    assert loaded.body == packed, (
        "the body is kept as it was served, before any decoding"
    )
    assert captures.read(capture, root=tmp_path) == packed
    assert unpacked(capture, loaded) == b'{"a": 1}'
    assert loaded.status_line == "HTTP/1.1 200 OK"
    assert list(loaded.headers) == headers, "headers keep their order and their repeats"
    assert loaded.fields["WARC-Payload-Digest"] == "sha256:" + hashing.sha256(packed)
    assert loaded.fields["Riffle-Feed"] == "prices"


def answer(status_line, body, outcome, detail="", headers=()):
    """Build an exchange that came to an answer no capture is made of."""
    stamp = Stamp(NOW, "fetched")
    return Fetched(
        Request("GET", URL, (("Accept", "*/*"),)),
        status_line,
        tuple(headers),
        body,
        stamp,
        outcome,
        None,
        detail,
    )


def test_every_attempt_has_a_line_whatever_it_came_to(tmp_path):
    until = NOW + timedelta(seconds=120)
    throttled = replace(
        answer("HTTP/1.1 429 Too Many", b"slow", Outcome.THROTTLED, "HTTP 429"),
        not_before=until,
    )
    silent = answer(None, None, Outcome.TRANSPORT, "timed out")
    with writer(tmp_path) as held:
        slowed = held.exchange(
            "prices", throttled, NOW, NOW + timedelta(seconds=1), due=NOW - HOUR
        )
        held.exchange("prices", silent, NOW + HOUR, NOW + HOUR)

    first, second = captures.attempts("example", root=tmp_path)
    line = json.loads(
        (tmp_path / "captures/attempts/example/2026/12.jsonl")
        .read_text()
        .splitlines()[0]
    )
    assert line == {
        "source": "example",
        "feed": "prices",
        "started": "2026-12-02T12:00:00Z",
        "finished": "2026-12-02T12:00:01Z",
        "outcome": "throttled",
        "status": 429,
        "bytes": 4,
        "sha256": hashing.sha256(b"slow"),
        "due": "2026-12-02T11:00:00Z",
        "not_before": "2026-12-02T12:02:00Z",
        "record": None,
        "exchange": slowed.attempt.exchange,
        "capturer": "collector",
        "url": URL,
        "detail": "HTTP 429",
    }
    assert line["exchange"].startswith("<urn:uuid:")
    assert (first.outcome, first.not_before, first.failed) == ("throttled", until, True)
    assert (
        second.outcome,
        second.status,
        second.bytes,
        second.detail,
        second.exchange,
    ) == (
        "transport",
        None,
        None,
        "timed out",
        None,
    )
    assert captures.captures("example", root=tmp_path) == [], (
        "an answer that kept nothing is no capture"
    )
    assert captures.attempts("example", since=NOW + HOUR, root=tmp_path) == [second]
    assert captures.attempts("example", "other", root=tmp_path) == []


def test_an_answer_that_keeps_no_capture_is_kept_whole_in_the_exchange_log(tmp_path):
    throttled = answer(
        "HTTP/1.1 429 Too Many Requests",
        b"slow down",
        Outcome.THROTTLED,
        headers=[("Retry-After", "120")],
    )
    failed = answer(
        "HTTP/1.1 503 Service Unavailable",
        b"<h1>busy</h1>",
        Outcome.TRANSPORT,
        headers=[("Server", "x")],
    )
    with writer(tmp_path) as held:
        attempts = [
            held.exchange("prices", one, NOW, NOW).attempt
            for one in (throttled, failed)
        ]

    for attempt, one in zip(attempts, (throttled, failed), strict=True):
        kept = captures.answer(attempt, root=tmp_path)
        assert kept is not None
        assert (kept.kind, kept.status_line, kept.headers, kept.body) == (
            records.RESPONSE,
            one.status_line,
            one.headers,
            one.body,
        )
        assert kept.fields["Riffle-Note"] == attempt.outcome
    (log,) = (tmp_path / "captures" / "exchanges" / "example" / "2026" / "12").iterdir()
    assert [seen.kind for seen in records.scan(log)] == [
        records.REQUEST,
        records.RESPONSE,
    ] * 2
    assert all(not seen.problems for seen in records.scan(log))
    assert captures.answer(
        captures.attempts("example", root=tmp_path)[0], root=tmp_path
    ) == captures.answer(attempts[0], root=tmp_path)


def test_a_replay_keeps_an_answer_once_however_often_it_is_handed_over(tmp_path):
    throttled = answer(
        "HTTP/1.1 429 Too Many Requests", b"slow down", Outcome.THROTTLED
    )
    for _v in range(2):
        with writer(tmp_path, replay=True) as held:
            held.exchange("prices", throttled, NOW, NOW)

    (log,) = (tmp_path / "captures" / "exchanges" / "example" / "2026" / "12").iterdir()
    assert [seen.kind for seen in records.scan(log)] == [
        records.REQUEST,
        records.RESPONSE,
    ]
    assert len(captures.attempts("example", root=tmp_path)) == 1


def test_bytes_cut_off_the_same_file_twice_in_one_second_are_both_kept_beside_it(
    tmp_path,
):
    file = tmp_path / "records.warc.gz"
    file.write_bytes(b"whole" + b"first torn")

    first = aside(file, 5, NOW)
    file.write_bytes(b"whole" + b"second torn")
    second = aside(file, 5, NOW)

    assert first != second
    assert (first.read_bytes(), second.read_bytes(), file.read_bytes()) == (
        b"first torn",
        b"second torn",
        b"whole",
    )


def test_the_same_bytes_again_are_a_revisit_whatever_the_caller_believed(tmp_path):
    first = keep(tmp_path)
    again = keep(tmp_path, at=NOW + HOUR, made=NOW)
    changed = keep(tmp_path, b'{"a": 2}', at=NOW + 2 * HOUR, made=NOW + HOUR)
    back = keep(tmp_path, at=NOW + 3 * HOUR, made=NOW + 2 * HOUR)

    assert [
        first.attempt.outcome,
        again.attempt.outcome,
        changed.attempt.outcome,
        back.attempt.outcome,
    ] == [
        "list",
        "unchanged",
        "list",
        "list",
    ], "only the feed's last capture makes a revisit"
    assert (again.capture.kind, again.capture.refers_to) == (
        records.REVISIT,
        first.capture.record,
    )
    assert captures.read(again.capture, root=tmp_path) == b'{"a": 1}'
    assert (
        captures.load(again.capture, root=tmp_path).fields["WARC-Refers-To-Target-URI"]
        == URL
    )


def test_captures_are_listed_by_the_sources_stamp_within_a_half_open_span(tmp_path):
    late = keep(tmp_path, b"3", at=NOW, made=NOW - HOUR).capture
    early = keep(tmp_path, b"1", at=NOW + HOUR, made=NOW - 3 * HOUR).capture
    other = keep(
        tmp_path, b"2", at=NOW + 2 * HOUR, made=NOW - 2 * HOUR, feed="sealed"
    ).capture

    def listed(*args, **more):
        return captures.captures("example", *args, root=tmp_path, **more)

    assert listed() == [early, other, late]
    assert listed("prices") == [early, late]
    assert listed(since=NOW - 2 * HOUR) == [other, late]
    assert listed(until=NOW - HOUR) == [early, other]
    assert listed(since=NOW - 3 * HOUR, until=NOW - 2 * HOUR) == [early]
    assert captures.captures("nobody", root=tmp_path) == []


def test_each_store_is_its_own_folder_and_a_source_reads_from_all_three(tmp_path):
    public = keep(tmp_path).capture
    private = keep(tmp_path, b"private", into=places.PRIVATE).capture
    with writer(tmp_path, into=places.OWNER) as held:
        own = held.resource(
            "collection",
            "urn:riffle:example:collection",
            b"mine",
            Stamp(NOW, "given"),
            NOW,
        )

    assert [capture.store for capture in (public, private, own.capture)] == list(
        places.STORES
    )
    assert (tmp_path / "captures-private" / "warc" / private.file).is_file()
    assert {
        capture.sha256 for capture in captures.captures("example", root=tmp_path)
    } == {hashing.sha256(body) for body in (b'{"a": 1}', b"private", b"mine")}
    with pytest.raises(ValueError, match="not a capture store"):
        writer(tmp_path, into="elsewhere")


def test_a_resource_and_a_conversion_say_what_they_are_and_carry_no_exchange(tmp_path):
    with writer(tmp_path, capturer=MIGRATION) as held:
        given = held.resource(
            "file",
            "urn:riffle:example:file",
            b"as given",
            Stamp(MADE, "given"),
            NOW,
            "text/csv",
            "x",
        )
        made = held.conversion(
            "list",
            "urn:riffle:example:list",
            b"unpacked",
            Stamp(MADE, "given"),
            NOW,
            "unpacked from a zip",
        )

    resource, conversion = given.capture, made.capture
    assert (resource.kind, resource.mime, resource.status) == (
        records.RESOURCE,
        "text/csv",
        None,
    )
    assert (conversion.kind, conversion.conversion) == (
        records.CONVERSION,
        "unpacked from a zip",
    )
    assert captures.load(resource, root=tmp_path).fields["Riffle-Note"] == "x"
    assert captures.load(conversion, root=tmp_path).status_line is None
    assert [
        seen.kind for seen in records.scan(tmp_path / "captures/warc" / resource.file)
    ] == [
        records.RESOURCE,
        records.CONVERSION,
    ]


def test_a_writer_holds_the_sources_lock_and_a_second_one_does_not_wait(tmp_path):
    with writer(tmp_path):
        with pytest.raises(Locked, match="state/example/lock"):
            writer(tmp_path).__enter__()
        with writer(tmp_path, source="another"):
            pass
    with writer(tmp_path):
        pass


def test_a_store_of_another_layout_is_not_written(tmp_path):
    keep(tmp_path)
    (tmp_path / "captures" / "layout_version").write_text("3\n")

    with pytest.raises(Unreadable, match="is not layout 2"):
        keep(tmp_path, b"more", at=NOW + HOUR)

    assert len(captures.captures("example", root=tmp_path)) == 1


def test_a_record_file_takes_records_until_it_is_full_and_then_a_new_one_starts(
    tmp_path,
):
    for hour in range(3):
        keep(tmp_path, Random(hour).randbytes(1200), at=NOW + hour * HOUR, size=1000)

    names = [
        path.name for path in record_files(tmp_path / "captures/warc/example/2026/12")
    ]
    assert names == [
        "example-20261202T120000Z-0.warc.gz",
        "example-20261202T130000Z-1.warc.gz",
        "example-20261202T140000Z-2.warc.gz",
    ]
    assert len(captures.captures("example", root=tmp_path)) == 3


def test_a_month_that_is_over_gets_a_sorted_index_beside_its_journal(tmp_path):
    then = datetime(2026, 10, 31, 23, tzinfo=UTC)
    keep(tmp_path, b"b", at=then, feed="zebra")
    keep(
        tmp_path,
        b"a",
        at=then + timedelta(minutes=1),
        feed="aardvark",
        capturer=MIGRATION,
    )
    keep(tmp_path)

    held = places.store(files.layout(tmp_path), places.PUBLIC)
    journal = files.read_lines(held.journal("example", (2026, 10)))
    assert files.read_lines(held.sorted("example", (2026, 10))) == sorted(journal)
    assert not held.sorted("example", (2026, 12)).exists(), (
        "the month still being written has its journal only"
    )
    assert [capture.feed for capture in captures.captures("example", root=tmp_path)][
        :2
    ] == [
        "zebra",
        "aardvark",
    ]


def test_a_replay_writes_each_capture_and_attempt_once_however_often_it_is_run(
    tmp_path,
):
    for _v in range(2):
        with writer(tmp_path, capturer=MIGRATION, replay=True) as held:
            first = held.exchange("prices", fetched(URL, b"1", MADE), NOW, NOW)
            same = held.exchange(
                "prices", fetched(URL, b"1", MADE), NOW + HOUR, NOW + HOUR
            )
            old = held.exchange(
                "prices", fetched(URL, b"0", MADE - HOUR), NOW - HOUR, NOW - HOUR
            )

    assert (first.fresh, same.fresh, old.fresh) == (False, False, False), (
        "the second run wrote nothing"
    )
    assert [a.outcome for a in captures.attempts("example", root=tmp_path)] == [
        "list",
        "list",
        "unchanged",
    ]
    assert len(captures.captures("example", root=tmp_path)) == 3
    assert same.capture.kind == records.REVISIT
    assert old.capture.kind == records.RESPONSE, (
        "a capture older than the one kept is not a revisit of it"
    )


def test_a_record_that_no_longer_matches_its_sha256_is_an_error_and_never_an_answer(
    tmp_path,
):
    capture = keep(tmp_path, b"A" * 4000).capture
    file = tmp_path / "captures/warc" / capture.file
    damaged = bytearray(file.read_bytes())
    start = capture.offset + capture.length // 2
    damaged[start : start + 8] = bytes(8)
    file.write_bytes(damaged)

    with pytest.raises(Unreadable):
        captures.read(capture, root=tmp_path)


def test_a_provider_sees_the_newest_body_unpacked_the_stamps_and_the_last_good_asking(
    tmp_path,
):
    packed = gzip.compress(b"new", mtime=0)
    keep(tmp_path, b"old", at=NOW - 40 * 24 * HOUR, made=NOW - 41 * 24 * HOUR)
    keep(tmp_path, packed, at=NOW, made=MADE, headers=[("Content-Encoding", "gzip")])
    request = Request("GET", URL, ())
    failed = Fetched(
        request, "HTTP/1.1 503 Busy", (), b"", Stamp(NOW, "fetched"), Outcome.TRANSPORT
    )
    with writer(tmp_path) as held:
        held.exchange("prices", failed, NOW + HOUR, NOW + HOUR)
        view = View(held.store, held.index, tmp_path)

        assert view.latest("prices") == b"new"
        assert view.latest("unknown") is None
        assert view.made("prices") == [NOW - 41 * 24 * HOUR, MADE]
        assert view.asked("prices") == NOW, (
            "a failed attempt is not an asking that was answered"
        )
        assert view.asked("unknown") is None
        assert view.checks("prices", NOW + HOUR) == [
            (NOW - 40 * 24 * HOUR, False),
            (NOW, False),
            (NOW + HOUR, True),
        ]
        later = held.exchange(
            "prices", fetched(URL, b"newer", NOW), NOW + 2 * HOUR, NOW + 2 * HOUR
        )
        view.noted(later.attempt)
        assert view.latest("prices") == b"newer"
        assert view.asked("prices") == NOW + 2 * HOUR
