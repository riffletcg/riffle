"""The second capture, from this machine's side.

It covers how a feed stands, and its bucket brought in.
"""

import gzip
import json
import shutil
from datetime import timedelta
from pathlib import Path
from urllib.parse import quote

import pytest

from riffle import captures
from riffle.captures import second
from riffle.captures.second import Cover, Via
from riffle.common import files, times
from tests.providers import test_cardkingdom, test_scryfall
from tests.providers.support import NOW, defined
from tests.unit.captures.support import TARGETS, keep

DAY = timedelta(days=1)
HOUR = timedelta(hours=1)
KINGDOM = TARGETS["cardkingdom"]
SOURCES = {name: defined(name) for name in ("cardkingdom", "scryfall")}
SLOT = NOW - 12 * HOUR
HALF = 12 * HOUR
KEY = "%Y%m%dT%H%M%SZ"
TRY = "captures/cardkingdom/pricelist/20261202T000000Z/20261202T000300Z"


def listing(price: str) -> bytes:
    """Return a whole price list with one price in it."""
    return test_cardkingdom.WHOLE.replace(b"0.25", price.encode())


def history(root: Path, until=NOW - 2 * DAY, days: int = 4) -> None:
    """Keep a feed's publishes a day apart, the last at a time given."""
    for back in reversed(range(days)):
        keep(root, KINGDOM, until - back * DAY, listing(f"1.{back}"))


def put(
    folder: Path, body: bytes, source="cardkingdom", feed="pricelist", slot=SLOT, **more
) -> Path:
    """Write one try's exchange into a bucket's folder as the second capture does.

    The try's folder is returned.
    """
    at = more.get("started", slot + timedelta(minutes=3))
    to = (
        folder
        / "captures"
        / source
        / quote(feed, safe="")
        / f"{slot:{KEY}}"
        / f"{at:{KEY}}"
    )
    to.mkdir(parents=True)
    (to / "body").write_bytes(body)
    held = {
        "version": 1,
        "source": source,
        "feed": feed,
        "slot": times.stamp(slot),
        "every_seconds": HALF.total_seconds(),
        "started": times.stamp(at),
        "finished": times.stamp(at + timedelta(seconds=2)),
        "request": {
            "method": "GET",
            "url": more.get("url", KINGDOM.url),
            "headers": [["Accept", "application/json"], ["User-Agent", "riffle/0"]],
        },
        "status": 200,
        "status_text": "OK",
        "headers": more.get("headers", [["content-type", "application/json"]]),
        "bytes": more.get("bytes", len(body)),
    }
    (to / "exchange.json").write_text(json.dumps(held), encoding="utf-8")
    return to


def miss(
    folder: Path,
    slot=SLOT,
    status=None,
    error="the connection was reset",
    tries=(30, 60),
) -> Path:
    """Write a slot's failed tries, so many minutes in, and return the slot's folder."""
    to = folder / "misses" / "cardkingdom" / "pricelist" / f"{slot:{KEY}}"
    for minutes in tries:
        at = slot + timedelta(minutes=minutes)
        held = {
            "version": 1,
            "source": "cardkingdom",
            "feed": "pricelist",
            "slot": times.stamp(slot),
            "every_seconds": HALF.total_seconds(),
            "started": times.stamp(at),
            "status": status if minutes == tries[-1] else None,
            "error": error if minutes == tries[-1] else "an earlier try's reason",
            "url": KINGDOM.url,
            "retry_at": times.stamp(at + timedelta(minutes=30)),
        }
        files.write_json(to / f"{at:{KEY}}.json", held)
    return to


def reconcile(tmp_path, now=NOW):
    return second.reconcile(
        SOURCES, tmp_path / "bucket", root=tmp_path / "data", now=now
    )


def kept(tmp_path, capturer=second.WORKER):
    found = captures.captures("cardkingdom", "pricelist", root=tmp_path / "data")
    return [capture for capture in found if capture.capturer == capturer]


def test_a_covered_feed_stands_by_its_last_check_and_half_its_publishes_shortest_life(
    tmp_path,
):
    history(tmp_path, until=NOW - HOUR)
    [stands] = second.standing(
        SOURCES["cardkingdom"],
        [Cover("pricelist")],
        root=tmp_path,
        now=NOW,
        every=5 * second.OLD / 576,
        beat=HOUR / 4,
    )
    assert (stands.source, stands.feed, stands.url) == (
        "cardkingdom",
        "pricelist",
        KINGDOM.url,
    )
    assert (stands.checked, stands.every) == (NOW - HOUR, HALF)
    assert stands.due_by == NOW - HOUR + HALF
    assert stands.entry() == {
        "source": "cardkingdom",
        "feed": "pricelist",
        "url": KINGDOM.url,
        "accept": "application/json",
        "hosts": ["api.cardkingdom.com"],
        "checked": "2026-12-02T11:00:00Z",
        "not_before": None,
        "due_by": "2026-12-02T23:00:00Z",
        "every_seconds": 43200,
        "via": None,
    }


def test_a_feed_is_left_out_until_it_is_covered_and_has_two_publishes_on_record(
    tmp_path,
):
    stands = {"root": tmp_path, "now": NOW, "every": 5 * HOUR / 60, "beat": HOUR / 4}
    assert second.standing(SOURCES["cardkingdom"], [Cover("*")], **stands) == []
    history(tmp_path, days=1)
    assert second.standing(SOURCES["cardkingdom"], [Cover("*")], **stands) == []
    history(tmp_path, until=NOW - HOUR, days=2)
    assert second.standing(SOURCES["cardkingdom"], [], **stands) == []
    assert second.standing(SOURCES["cardkingdom"], [Cover("sealed")], **stands) == []
    assert [
        one.feed
        for one in second.standing(SOURCES["cardkingdom"], [Cover("*")], **stands)
    ] == ["pricelist"]


def test_a_wait_the_source_asked_for_is_passed_on_while_it_is_still_to_come(tmp_path):
    history(tmp_path, until=NOW - HOUR)
    state = files.layout(tmp_path).state("cardkingdom")
    waits = {"pricelist": times.stamp(NOW + HOUR), "sealed": times.stamp(NOW - HOUR)}
    files.write_json(state / "not_before.json", {"version": 1, "data": waits})
    files.write_json(
        state / "pace.json",
        {"version": 1, "data": {"paused_until": times.stamp(NOW + 2 * HOUR)}},
    )
    [stands] = second.standing(
        SOURCES["cardkingdom"],
        [Cover("pricelist")],
        root=tmp_path,
        now=NOW,
        every=HOUR / 12,
        beat=HOUR / 4,
    )
    assert stands.not_before == NOW + 2 * HOUR
    assert second.paused(files.layout(tmp_path), "cardkingdom", NOW) == (
        {"pricelist": NOW + HOUR},
        NOW + 2 * HOUR,
    )


def test_a_feed_whose_address_another_feed_names_is_told_with_how_to_find_it(tmp_path):
    scryfall = TARGETS["scryfall"]
    for back in (3, 2, 1):
        at = NOW - back * DAY
        keep(
            tmp_path,
            TARGETS["scryfall"].__class__(
                "scryfall", "bulk-data", test_scryfall.INDEX_URL, test_scryfall.index()
            ),
            at,
        )
        keep(tmp_path, scryfall, at, gzip.compress(f'{{"id": "{back}"}}\n'.encode()))
    rules = second.covers(
        [
            {
                "feed": "bulk/default_cards",
                "via": {
                    "feed": "bulk-data",
                    "list": "data",
                    "where": {"type": "default_cards"},
                    "keys": ["jsonl_download_uri", "download_uri"],
                },
            }
        ]
    )
    assert rules == (
        Cover(
            "bulk/default_cards",
            Via(
                "bulk-data",
                "data",
                {"type": "default_cards"},
                ("jsonl_download_uri", "download_uri"),
            ),
        ),
    )
    [stands] = second.standing(
        SOURCES["scryfall"],
        rules,
        root=tmp_path,
        now=NOW,
        every=HOUR / 12,
        beat=HOUR / 4,
    )
    assert stands.feed == "bulk/default_cards"
    assert stands.via == {
        "feed": "bulk-data",
        "url": test_scryfall.INDEX_URL,
        "accept": "application/json",
        "list": "data",
        "where": {"type": "default_cards"},
        "keys": ["jsonl_download_uri", "download_uri"],
    }


def test_a_rule_that_is_not_one_is_refused():
    with pytest.raises(second.BadCover, match="not a rule"):
        second.covers([{"via": {}}])
    with pytest.raises(second.BadCover, match="not a rule"):
        second.covers([{"feed": "a", "via": {"feed": "b"}}])
    assert second.covers(None) == ()


def test_a_slot_only_the_second_capture_has_is_imported_as_the_workers_capture(
    tmp_path,
):
    history(tmp_path / "data")
    body = listing("9.99")
    put(tmp_path / "bucket", body)
    done = reconcile(tmp_path)
    assert done.imported == ["cardkingdom pricelist from 2026-12-02T00:00:00Z"]
    assert (
        done.read,
        done.same,
        done.differ,
        done.lost,
        done.waiting,
        done.notices,
    ) == (
        1,
        [],
        [],
        [],
        [],
        [],
    )
    [capture] = kept(tmp_path)
    assert captures.read(capture, root=tmp_path / "data") == body
    assert capture.at == SLOT + timedelta(minutes=3)
    [attempt] = [
        a
        for a in captures.attempts("cardkingdom", root=tmp_path / "data")
        if a.capturer == "worker"
    ]
    assert (
        attempt.detail
        == "kept by the second capture for the slot from 2026-12-02T00:00:00Z"
    )
    assert captures.fsck(root=tmp_path / "data").ok


def test_what_is_dealt_with_is_set_aside_in_the_folder_and_a_second_read_does_nothing(
    tmp_path,
):
    history(tmp_path / "data")
    put(tmp_path / "bucket", listing("9.99"))
    saved = tmp_path / "saved"
    shutil.copytree(tmp_path / "bucket", saved)
    done = reconcile(tmp_path)
    assert done.moved == [TRY]
    assert (tmp_path / "bucket" / "reconciled" / done.moved[0] / "body").exists()
    assert not (tmp_path / "bucket" / done.moved[0]).exists()
    again = reconcile(tmp_path)
    assert (again.read, again.imported, again.moved) == (0, [], [])
    # The same objects handed over again, as when the note of them is lost, write
    # nothing.
    shutil.rmtree(tmp_path / "bucket")
    shutil.copytree(saved, tmp_path / "bucket")
    reconcile(tmp_path)
    assert len(kept(tmp_path)) == 1
    assert (
        len(
            [
                a
                for a in captures.attempts("cardkingdom", root=tmp_path / "data")
                if a.capturer == "worker"
            ]
        )
        == 1
    )


def test_a_body_still_in_its_encoding_is_kept_as_it_was_served(tmp_path):
    history(tmp_path / "data")
    packed = gzip.compress(listing("9.99"))
    put(tmp_path / "bucket", packed, headers=[["Content-Encoding", "gzip"]])
    assert reconcile(tmp_path).imported
    [capture] = kept(tmp_path)
    loaded = captures.load(capture, root=tmp_path / "data")
    assert (loaded.body, dict(loaded.headers)) == (packed, {"Content-Encoding": "gzip"})


def test_a_slot_both_have_with_the_same_content_writes_nothing_whatever_the_encoding(
    tmp_path,
):
    history(tmp_path / "data")
    body = listing("9.99")
    keep(tmp_path / "data", KINGDOM, SLOT + HOUR, body)
    put(
        tmp_path / "bucket", gzip.compress(body), headers=[["Content-Encoding", "gzip"]]
    )
    done = reconcile(tmp_path)
    assert (done.same, done.imported, done.differ) == (
        ["cardkingdom pricelist from 2026-12-02T00:00:00Z"],
        [],
        [],
    )
    assert kept(tmp_path) == []
    assert done.moved


def test_a_slot_both_have_with_different_content_keeps_both_and_tells_a_person(
    tmp_path,
):
    history(tmp_path / "data")
    keep(tmp_path / "data", KINGDOM, SLOT + HOUR, listing("5.00"))
    put(tmp_path / "bucket", listing("9.99"))
    done = reconcile(tmp_path)
    assert done.differ == ["cardkingdom pricelist from 2026-12-02T00:00:00Z"]
    assert done.notices == [
        "this machine and the second capture differ on cardkingdom pricelist from "
        "2026-12-02T00:00:00Z; both are kept"
    ]
    assert len(kept(tmp_path)) == 1
    assert len(kept(tmp_path, "collector")) == 5


def test_a_slot_neither_has_is_lost_with_an_attempt_line_that_says_so_once(tmp_path):
    history(tmp_path / "data")
    miss(tmp_path / "bucket")
    done = reconcile(tmp_path)
    assert done.lost == ["cardkingdom pricelist from 2026-12-02T00:00:00Z"]
    assert done.notices == [
        "cardkingdom pricelist from 2026-12-02T00:00:00Z was missed by this machine "
        "and by the second capture"
    ]
    [line] = [
        a
        for a in captures.attempts("cardkingdom", root=tmp_path / "data")
        if a.capturer == "worker"
    ]
    assert (line.outcome, line.failed, line.started) == ("transport", True, SLOT + HOUR)
    assert line.detail.endswith("whose last try: the connection was reset")
    assert done.moved == ["misses/cardkingdom/pricelist/20261202T000000Z"]
    assert reconcile(tmp_path).read == 0


def test_a_miss_this_machine_made_good_is_reef_only_and_one_whose_slot_is_open_waits(
    tmp_path,
):
    history(tmp_path / "data")
    keep(tmp_path / "data", KINGDOM, SLOT + 2 * HOUR, listing("5.00"))
    miss(tmp_path / "bucket")
    miss(tmp_path / "bucket", slot=NOW - HOUR, status=429, error="")
    done = reconcile(tmp_path)
    assert (done.reef_only, done.lost) == (
        ["cardkingdom pricelist from 2026-12-02T00:00:00Z"],
        [],
    )
    assert done.waiting == [
        "cardkingdom pricelist from 2026-12-02T11:00:00Z: the slot is not over,"
        " and the second capture may yet get it"
    ]
    later = reconcile(tmp_path, now=NOW + DAY)
    assert later.lost == ["cardkingdom pricelist from 2026-12-02T11:00:00Z"]
    assert [
        a.outcome
        for a in captures.attempts("cardkingdom", root=tmp_path / "data")
        if a.capturer == "worker"
    ] == ["throttled"]


def test_a_miss_the_second_capture_made_good_itself_is_only_moved(tmp_path):
    history(tmp_path / "data")
    miss(tmp_path / "bucket")
    put(tmp_path / "bucket", listing("9.99"))
    done = reconcile(tmp_path)
    assert (done.imported, done.lost, len(done.moved)) == (
        ["cardkingdom pricelist from 2026-12-02T00:00:00Z"],
        [],
        2,
    )


def test_a_body_without_the_encoding_its_headers_name_is_kept_with_them_set_aside(
    tmp_path,
):
    history(tmp_path / "data")
    body = listing("9.99")
    put(
        tmp_path / "bucket",
        body,
        headers=[["Content-Encoding", "gzip"], ["Content-Length", "20"]],
    )
    assert reconcile(tmp_path).imported
    [capture] = kept(tmp_path)
    loaded = captures.load(capture, root=tmp_path / "data")
    assert loaded.body == body
    assert ("X-Archive-Orig-Content-Encoding", "gzip") in loaded.headers
    assert "Content-Encoding" not in dict(loaded.headers)
    [attempt] = [
        a
        for a in captures.attempts("cardkingdom", root=tmp_path / "data")
        if a.capturer == "worker"
    ]
    assert "the body is as decoded, not as served" in attempt.detail


def test_an_answer_the_sources_reader_finds_not_whole_is_not_kept_and_the_slot_is_lost(
    tmp_path,
):
    history(tmp_path / "data")
    put(tmp_path / "bucket", listing("9.99")[:-10])
    done = reconcile(tmp_path)
    assert (done.lost, done.imported, kept(tmp_path)) == (
        ["cardkingdom pricelist from 2026-12-02T00:00:00Z"],
        [],
        [],
    )
    [attempt] = [
        a
        for a in captures.attempts("cardkingdom", root=tmp_path / "data")
        if a.capturer == "worker"
    ]
    assert attempt.outcome == "partial"


def test_what_cannot_be_dealt_with_stays_and_is_named_and_is_told_after_two_days(
    tmp_path,
):
    history(tmp_path / "data")
    put(tmp_path / "bucket", listing("9.99"), bytes=5)
    put(tmp_path / "bucket", b"x", source="nowhere")
    miss(tmp_path / "bucket", slot=NOW - HOUR)
    done = reconcile(tmp_path)
    assert done.waiting == [
        "cardkingdom pricelist from 2026-12-02T00:00:00Z: its body is not the 5 bytes "
        "the exchange names",
        "cardkingdom pricelist from 2026-12-02T11:00:00Z: the slot is not over,"
        " and the second capture may yet get it",
        "nowhere: there is no source of that name",
    ]
    assert (done.moved, done.stuck, kept(tmp_path)) == ([], [], [])
    late = reconcile(tmp_path, now=SLOT + 2 * DAY + HOUR)
    assert late.stuck == [TRY, TRY.replace("cardkingdom", "nowhere")]
    assert f"{TRY} has waited in the bucket more than two days" in late.notices


def test_a_try_cut_short_before_its_exchange_was_written_is_set_aside_once_it_is_old(
    tmp_path,
):
    history(tmp_path / "data")
    cut = Path("captures/cardkingdom/pricelist/20261202T000000Z/20261202T000100Z")
    (tmp_path / "bucket" / cut).mkdir(parents=True)
    (tmp_path / "bucket" / cut / "body").write_bytes(b"half a list")
    put(tmp_path / "bucket", listing("9.99"))
    done = reconcile(tmp_path)
    assert (done.imported, done.moved, done.waiting) == (
        ["cardkingdom pricelist from 2026-12-02T00:00:00Z"],
        [TRY],
        [],
    )
    late = reconcile(tmp_path, now=SLOT + 2 * DAY + HOUR)
    assert (late.moved, late.stuck, late.notices) == ([cut.as_posix()], [], [])


def test_an_index_and_the_file_it_names_are_brought_in_in_the_order_they_were_asked(
    tmp_path,
):
    index = test_scryfall.index()
    put(
        tmp_path / "bucket", index, "scryfall", "bulk-data", url=test_scryfall.INDEX_URL
    )
    put(
        tmp_path / "bucket",
        test_scryfall.WHOLE,
        "scryfall",
        "bulk/default_cards",
        url=test_scryfall.FILE_URL,
        started=SLOT + timedelta(minutes=4),
    )
    done = reconcile(tmp_path)
    assert done.imported == [
        "scryfall bulk-data from 2026-12-02T00:00:00Z",
        "scryfall bulk/default_cards from 2026-12-02T00:00:00Z",
    ]
    [bulk] = captures.captures("scryfall", "bulk/default_cards", root=tmp_path / "data")
    assert (bulk.capturer, bulk.stamp, bulk.basis) == (
        "worker",
        test_scryfall.UPDATED,
        "the index's updated_at",
    )
