"""riffle captures: each command on a temporary store, with made-up sites only."""

import shutil

import httpx
import pytest

from riffle import captures, runs
from riffle.common import hashing
from riffle.sources.http import Client
from tests.cli.conftest import document, lines
from tests.conftest import invoke
from tests.providers import test_cardkingdom
from tests.providers.support import NOW, Site
from tests.unit.captures.support import FIXTURE, TARGETS, Clock
from tests.unit.captures.test_shadow import PACKED, URL, record

TARGET = TARGETS["cardkingdom"]


@pytest.fixture
def site(monkeypatch):
    """A made-up site the collect command asks, not the network; no wait is slept."""
    clock = Clock()
    served = Site()
    real = captures.collect

    def collect(definition, **more):
        client = Client(
            definition.hosts, transport=httpx.MockTransport(served), clock=clock
        )
        try:
            return real(
                definition, client=client, clock=clock, sleep=clock.sleep, **more
            )
        finally:
            client.close()

    monkeypatch.setattr(captures, "collect", collect)
    return served


@pytest.fixture
def store(tmp_path):
    """A copy of the fixture store, as the data directory's flag names it."""
    shutil.copytree(FIXTURE, tmp_path / "data")
    return str(tmp_path / "data")


def test_collect_records_each_attempt_and_a_second_run_keeps_nothing_new(
    site, tmp_path
):
    site.pages[TARGET.url] = TARGET.whole
    where = ("--data-dir", str(tmp_path))

    first = lines("captures", "collect", "cardkingdom", *where)
    second = document("captures", "collect", "cardkingdom", *where)

    assert "pricelist: list" in first
    assert first[-1].startswith("cardkingdom: ") and first[-1].endswith(
        "1 kept, 0 failed"
    )
    assert "list" not in [
        each["outcome"] for each in second["attempts"] if each["feed"] == "pricelist"
    ]
    assert len(captures.captures("cardkingdom", "pricelist", root=tmp_path)) == 1
    assert len(captures.attempts("cardkingdom", "pricelist", root=tmp_path)) >= 1


def test_collect_exits_1_when_an_attempt_fails_and_2_for_a_source_nobody_defined(
    site, tmp_path
):
    site.pages[TARGET.url] = (503,)

    said = lines(
        "captures", "collect", "cardkingdom", "--data-dir", str(tmp_path), code=1
    )

    assert any(line.startswith("pricelist: transport") for line in said)
    assert "nosuch is not a source" in invoke("captures", "collect", "nosuch").output
    assert invoke("captures", "collect", "nosuch").exit_code == 2


def test_list_and_attempts_read_the_store_within_the_days_asked(store):
    listed = lines("captures", "list", "example", "--data-dir", store)
    kept = document(
        "captures",
        "list",
        "example",
        "prices",
        "--since",
        "2026-12-01",
        "--data-dir",
        store,
    )
    tried = document(
        "captures",
        "attempts",
        "example",
        "--until",
        "2026-12-02T12:00:00Z",
        "--data-dir",
        store,
    )

    assert len(listed) == 5
    assert listed[0].split("  ")[1:3] == ["prices", "response"]
    assert [each["kind"] for each in kept] == ["response"]
    assert [each["outcome"] for each in tried] == ["list", "unchanged", "list"]
    assert lines("captures", "attempts", "example", "prices", "--data-dir", store)[
        -1
    ].endswith("transport  timed out")
    assert (
        invoke(
            "captures", "list", "example", "--since", "yesterday", "--data-dir", store
        ).exit_code
        == 2
    )


def test_read_writes_a_captures_bytes_and_describes_it_with_json(store, tmp_path):
    out = tmp_path / "prices.json"

    assert lines("captures", "read", "example", "prices", "--data-dir", store) == [
        '{"prices": []}'
    ]
    lines(
        "captures",
        "read",
        "example",
        "prices",
        "--sha256",
        "ec7a",
        "-o",
        str(out),
        "--data-dir",
        store,
    )
    described = document(
        "captures", "read", "manabox", "collection", "--data-dir", store
    )

    assert hashing.sha256(out).startswith("ec7a"), "the bytes are the ones served"
    assert (described["store"], described["kind"]) == ("captures-owner", "resource")
    assert lines(
        "captures", "read", "example", "nothing", "--data-dir", store, code=1
    ) == ["no capture of example nothing is kept"]


def test_add_keeps_a_file_once(tmp_path):
    export = tmp_path / "collection.csv"
    export.write_text("Name,Quantity\nIsland,4\n", encoding="utf-8")
    where = ("--data-dir", str(tmp_path / "data"))

    first = lines("captures", "add", str(export), "manabox", *where)
    second = lines("captures", "add", str(export), "manabox", *where)

    assert first[0].startswith("kept manabox collection, sha256 ")
    assert second[0].startswith("already kept manabox collection")
    assert (
        invoke(
            "captures", "add", str(tmp_path / "none.csv"), "manabox", *where
        ).exit_code
        == 2
    )


def test_fsck_passes_a_sound_store_and_exits_3_on_one_that_is_not(store, tmp_path):
    assert lines("captures", "fsck", "--data-dir", store)[-1] == (
        "5 record files, 10 records, 6 captures, 6 attempts: 0 wrong"
    )
    journal = next((tmp_path / "data" / "captures" / "index").rglob("12.journal"))
    journal.write_text("", encoding="utf-8")

    found = document(
        "captures", "fsck", "--source", "example", "--data-dir", store, code=3
    )

    assert found["ok"] is False
    assert {each["kind"] for each in found["findings"]} == {"unindexed", "dangling"}
    assert lines("captures", "fsck", "--repair", "--data-dir", store)[-1].endswith(
        ": 0 wrong"
    )


def test_digest_writes_a_day_once_says_it_is_not_signed_and_checks(store, tmp_path):
    where = ("--data-dir", store)

    wrote = lines("captures", "digest", "2026-12-03", *where)
    again = document("captures", "digest", "2026-12-03", *where)

    assert wrote[0].startswith("2026-12-03: written, ") and wrote[0].endswith(
        ", not signed"
    )
    assert (again["digests"][0]["written"], again["digests"][0]["signed"]) == (
        False,
        False,
    )
    assert lines("captures", "digest", "--check", *where)[0].startswith(
        "2026-12-03: kept"
    )
    journal = next((tmp_path / "data" / "captures" / "index").rglob("12.journal"))
    journal.write_text(
        journal.read_text(encoding="utf-8").replace("prices", "price"), encoding="utf-8"
    )
    assert document("captures", "digest", "--check", *where, code=3)["wrong"]
    assert lines("captures", "digest", "2026-12-01", *where, code=1)
    assert invoke("captures", "digest", "soon", *where).exit_code == 2


def test_ingest_reads_one_day_of_recorded_exchanges_once(tmp_path):
    headers = [("Content-Type", "application/json"), ("Content-Encoding", "gzip")]
    record(tmp_path / "kept", "cardkingdom", NOW, URL, body=PACKED, headers=headers)
    record(
        tmp_path / "kept",
        "cardkingdom",
        NOW.replace(day=1),
        URL,
        body=PACKED,
        headers=headers,
    )
    asked = (
        "captures",
        "ingest",
        "cardkingdom",
        "--from",
        str(tmp_path / "kept"),
        "--day",
        "2026-12-02",
    )
    where = ("--data-dir", str(tmp_path / "data"))

    first = lines(*asked, *where)
    second = document(*asked, *where)

    assert first == ["cardkingdom 2026-12-02: read 1, kept 1 captures and 1 attempts"]
    assert (second["read"], second["kept"], second["attempts"]) == (1, 0, 0)
    (capture,) = captures.captures("cardkingdom", root=tmp_path / "data")
    assert capture.sha256 == hashing.sha256(PACKED)
    (attempt,) = captures.attempts("cardkingdom", root=tmp_path / "data")
    assert (
        "read in from the earlier collector's recorded exchange 2026-12-02/"
        in attempt.detail
    )


def test_ingest_exits_1_on_a_body_not_the_recorders_and_2_without_a_folder_or_day(
    tmp_path,
):
    record(tmp_path / "kept", "cardkingdom", NOW, URL, body=PACKED, sha256="0" * 64)
    asked = (
        "captures",
        "ingest",
        "cardkingdom",
        "--day",
        "2026-12-02",
        "--data-dir",
        str(tmp_path / "data"),
    )

    assert lines(*asked, "--from", str(tmp_path / "kept"), code=1)[-1].startswith(
        "refused: "
    )
    assert "no folder of recorded exchanges" in invoke(*asked).output
    assert invoke(*asked).exit_code == 2
    assert (
        invoke(*asked[:3], "--from", str(tmp_path / "kept"), "--day", "soon").exit_code
        == 2
    )


def test_migrate_says_what_became_of_every_file_and_exits_3_while_one_has_no_rule(
    tmp_path,
):
    old = tmp_path / "old"
    kept = runs.keep(
        old / "cardkingdom" / "lists" / "pricelist", NOW, test_cardkingdom.WHOLE
    )
    (old / "sync.log").write_text("ran\n", encoding="utf-8")
    where = ("--data-dir", str(tmp_path / "data"))

    said = lines("captures", "migrate", str(old), *where)
    again = document("captures", "migrate", str(old), *where)

    assert any(
        line.startswith("price lists: migrated; 1 files, ") and "1 records" in line
        for line in said
    )
    assert said[-1] == "3 files: migrated"
    assert (again["ok"], sum(row["records"] for row in again["rows"])) == (True, 0)
    (capture,) = captures.captures("cardkingdom", "pricelist", root=tmp_path / "data")
    assert capture.sha256 == kept.sha256

    (old / "strange.bin").write_bytes(b"x")
    assert lines("captures", "migrate", str(old), *where, code=3)[-2:] == [
        "no rule: strange.bin",
        "4 files: nothing written",
    ]


def test_migrate_checks_a_listing_first_and_refuses_one_it_cannot_read(tmp_path):
    old = tmp_path / "old"
    old.mkdir()
    (old / "sync.log").write_text("ran\n", encoding="utf-8")
    listing = tmp_path / "listing.txt"
    listing.write_text(
        f"{'0' * 64}  ./sync.log\n{'1' * 64}  ./gone.log\n", encoding="utf-8"
    )
    asked = (
        "captures",
        "migrate",
        str(old),
        "--listing",
        str(listing),
        "--data-dir",
        str(tmp_path / "data"),
    )

    said = lines(*asked, code=3)

    assert said == [
        "listing of 2 files: 1 missing, 0 extra, 1 changed",
        "  missing: gone.log",
        "  changed: sync.log",
        "1 files: nothing written",
    ]
    listing.write_text("not a listing\n", encoding="utf-8")
    assert "line 1 is not a SHA-256 and a path" in lines(*asked, code=1)[0]
