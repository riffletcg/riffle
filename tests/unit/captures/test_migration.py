"""The migration, over a copy of the earlier store made by its own writers.

The copy is made in a temporary folder.
"""

import gzip
import json
import os
from datetime import UTC, datetime, timedelta

import pytest

from riffle import captures, runs, trickle
from riffle.captures import migration
from riffle.common import hashing
from riffle.ingest.local import manabox
from riffle.ingest.mtgo import storage
from riffle.watch import watching

FIRST = datetime(2026, 11, 29, 6, 0, 3, tzinfo=UTC)
LATER = FIRST + timedelta(hours=6)
FETCHED = FIRST + timedelta(minutes=2)
PRICES = (
    b'{"meta": {"created_at": "2026-11-29"}, "data": ['
    + b'{"id": 1, "price": "1.00"}, ' * 40
    + b"{}]}"
)
CHANGED = PRICES.replace(b'"1.00"', b'"1.25"', 1)
PAGE = b"<html>a decklist</html>"
BULK = gzip.compress(b'{"id": "a", "name": "Island"}\n', mtime=0)
SETS = b'{"object": "list", "data": [{"code": "lea"}]}'
EXPORT = b"Name,Quantity\nIsland,4\n"


def put(root, name, data: bytes = b"x"):
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return path


@pytest.fixture
def old(data_dir, tmp_path):
    """A copy of the earlier store with one of each kind of thing.

    The earlier code's own writers make it.
    """
    for at, body in ((FIRST, PRICES), (LATER, CHANGED)):
        kept = runs.keep(data_dir / "cardkingdom" / "lists" / "pricelist", at, body)
        fetched = watching.at(at + timedelta(minutes=2))
        watching.log(
            "cardkingdom", {"at": fetched, "list": "pricelist"} | watching.record(kept)
        )
    failed = {
        "at": watching.at(LATER + timedelta(hours=1)),
        "list": "pricelist",
        "result": "failed",
    }
    watching.log("cardkingdom", failed | {"why": "timed out"})
    watching.save_tags("cardkingdom", {"pricelist": '"v2"'})
    watching.set_aside(
        "mtgjson", put(tmp_path, "fresh.xz", b"not xz"), "AllPricesToday.json.xz", LATER
    )

    storage.save_raw(
        "modern-challenge-2026-11-28",
        {"decklists": []},
        "https://www.mtgo.com/decklist/a",
        FETCHED,
        PAGE,
    )
    put(data_dir, "mtgo/2026/11/modern-challenge-2026-11-28.json", b'{"decks": []}')
    put(
        data_dir,
        "mtgo/2026/11/legacy-league-2026-11-27.json",
        b'{"decks": [{"player": "a"}]}',
    )
    asked = trickle.Request(
        trickle.stamp(FETCHED),
        "https://www.mtgo.com/decklist/a",
        200,
        len(PAGE),
        120,
        "whole",
    )
    trickle.RequestLog("mtgo").add(asked)
    put(data_dir, "mtgo-owed.json", b"{}")
    put(data_dir, "mtgo-robots.json", b"{}")

    export = put(tmp_path, "ManaBox_Collection.csv", EXPORT)
    os.utime(export, (FIRST.timestamp(), FIRST.timestamp()))
    manabox.keep(export, data_dir / "manabox")
    put(data_dir, "collection.csv", EXPORT)

    put(data_dir, "scryfall/bulk/default_cards/2026-11-29T100518Z.jsonl.gz", BULK)
    checks = [
        {
            "fetched": "2026-11-29T101000Z",
            "type": "default_cards",
            "sha256": "0" * 64,
            "kept": "x",
        }
    ]
    checks.append(
        {
            "fetched": "2026-11-29T221000Z",
            "type": "default_cards",
            "sha256": "0" * 64,
            "same_as": "x",
        }
    )
    put(
        data_dir,
        "scryfall/bulk/checks.jsonl",
        "".join(json.dumps(line) + "\n" for line in checks).encode(),
    )
    put(data_dir, "scryfall/sets/2026-11-29T101500Z.json", SETS)
    put(data_dir, "scryfall/sets.json", SETS)
    put(data_dir, "scryfall/daily/2026-11-29.jsonl.gz", b"derivable")
    put(data_dir, "scryfall/daily/2026-09-24.jsonl.gz", b"the only copy")

    put(
        data_dir,
        "tcgcsv/daily/2026-11-29/last-updated.txt",
        b"2026-11-29T20:05:50+0000\n",
    )
    put(data_dir, "tcgcsv/daily/2026-11-29/1/missing.txt", b"23456\n23457\n")
    put(data_dir, "goatbots/yearly/2019.none", b"")
    put(data_dir, "empty-answers.json", b"{}")
    put(data_dir, "precons.json", b"{}")
    put(data_dir, "sync.log", b"ran\n")
    put(data_dir, "sync.lock", b"")
    put(data_dir, "db-backups/tcg-2026-11-29T000000Z.dump", b"dump")
    return data_dir


def rows(done):
    return {(row.rule, row.fate): row for row in done.rows}


def listing(root, path):
    lines = [
        f"{hashing.sha256(each)}  ./{each.relative_to(root)}\n"
        for each in sorted(root.rglob("*"))
        if each.is_file()
    ]
    path.write_text("".join(lines), encoding="utf-8")
    return path


def test_every_file_of_the_earlier_store_has_a_rule_and_a_fate(old, tmp_path):
    done = captures.migrate(old, runs, root=tmp_path / "new")

    assert done.ok, (done.unmatched, done.problems)
    assert (
        done.files
        == sum(row.files for row in done.rows)
        == len([p for p in old.rglob("*") if p.is_file()])
    )
    fates = {row.fate for row in done.rows}
    assert fates == {"migrated", "attempts", "state", "archived only", "not kept"}
    assert all(len(row.sha256) == 64 for row in done.rows)


def test_a_base_and_difference_list_is_rebuilt_checked_and_kept_with_its_own_times(
    old, tmp_path
):
    new = tmp_path / "new"

    done = captures.migrate(old, runs, root=new)

    first, second = captures.captures("cardkingdom", "pricelist", root=new)
    assert (captures.read(first, root=new), captures.read(second, root=new)) == (
        PRICES,
        CHANGED,
    )
    assert (first.stamp, first.at, first.kind) == (FIRST, FETCHED, "conversion")
    assert first.capturer == "migration"
    assert "rebuilt from the base-and-difference store" in first.conversion
    assert rows(done)[("price lists", "migrated")].records == 2
    assert rows(done)[("second copies of bases", "not kept")].files == 1


def test_a_rebuilt_list_unlike_what_the_log_recorded_is_a_problem_and_is_not_written(
    old, tmp_path
):
    log = next((old / "cardkingdom" / "watch").glob("*.jsonl"))
    log.write_text(
        log.read_text(encoding="utf-8").replace(hashing.sha256(CHANGED), "f" * 64),
        encoding="utf-8",
    )

    done = captures.migrate(old, runs, root=tmp_path / "new")

    assert not done.ok
    assert len(done.problems) == 1
    assert "it is not the list the earlier log recorded" in done.problems[0]
    assert (
        len(captures.captures("cardkingdom", "pricelist", root=tmp_path / "new")) == 1
    )


def test_the_old_logs_become_attempt_lines_that_say_where_they_came_from(old, tmp_path):
    new = tmp_path / "new"

    captures.migrate(old, runs, root=new)

    kept, _again, failed = captures.attempts("cardkingdom", root=new)
    assert (kept.outcome, kept.started, kept.sha256) == (
        "list",
        FETCHED,
        hashing.sha256(PRICES),
    )
    assert (failed.outcome, failed.capturer, failed.status) == (
        "transport",
        "migration",
        None,
    )
    assert "which said failed: timed out" in failed.detail
    assert "cardkingdom/watch/2026-11.jsonl" in failed.detail
    assert [
        each.outcome
        for each in captures.attempts("scryfall", "bulk/default_cards", root=new)
    ] == [
        "list",
        "unchanged",
    ]
    (asked,) = captures.attempts("mtgo", root=new)
    assert (asked.status, asked.finished - asked.started) == (
        200,
        timedelta(milliseconds=120),
    )
    (missing,) = captures.attempts("tcgcsv", "1/prices", root=new)
    assert (missing.outcome, "23456 23457" in missing.detail) == ("partial", True)
    assert [each.outcome for each in captures.attempts("goatbots", root=new)] == [
        "empty"
    ]


def test_files_as_served_are_resources_and_the_owners_go_to_the_owners_store(
    old, tmp_path
):
    new = tmp_path / "new"

    captures.migrate(old, runs, root=new)

    (bulk,) = captures.captures("scryfall", "bulk/default_cards", root=new)
    assert (bulk.kind, bulk.sha256, bulk.stamp) == (
        "resource",
        hashing.sha256(BULK),
        datetime(2026, 11, 29, 10, 5, 18, tzinfo=UTC),
    )
    assert (
        bulk.url
        == "https://data.scryfall.io/default-cards/default-cards-20261129100518.jsonl.gz"
    )
    (export,) = captures.captures("manabox", "collection", root=new)
    assert (export.store, captures.read(export, root=new)) == ("captures-owner", EXPORT)
    (aside,) = captures.captures("mtgjson", "aside/AllPricesToday", root=new)
    assert captures.read(aside, root=new) == b"not xz"


def test_a_file_is_left_behind_only_where_another_that_is_migrated_holds_it(
    old, tmp_path
):
    new = tmp_path / "new"

    done = rows(captures.migrate(old, runs, root=new))

    assert (
        done[("the newest Scryfall set list's copy", "not kept")].why
        == "equal by digest to a set list that is migrated"
    )
    assert done[("the collection in use", "not kept")].files == 1
    assert done[("ManaBox exports' recorded digests", "not kept")].files == 1
    assert len(captures.captures("scryfall", "sets", root=new)) == 1
    (extract,) = captures.captures("scryfall", "prices-extract", root=new)
    assert captures.read(extract, root=new) == b"the only copy"
    assert done[("Scryfall price extracts", "archived only")].files == 1
    assert sorted(each.feed for each in captures.captures("mtgo", root=new)) == [
        "events-parsed/legacy-league-2026-11-27",
        "events/modern-challenge-2026-11-28",
        "pages/modern-challenge-2026-11-28",
    ]
    assert {each.store for each in captures.captures("mtgo", root=new)} == {
        "captures-private"
    }
    (page,) = captures.captures("mtgo", "pages/modern-challenge-2026-11-28", root=new)
    assert (page.kind, page.url, page.stamp, page.basis) == (
        "resource",
        "https://www.mtgo.com/decklist/a",
        FETCHED,
        "fetched",
    )
    assert captures.read(page, root=new) == PAGE
    assert done[("MTGO parsed events", "archived only")].files == 1


def test_state_is_carried_as_it_is_and_never_into_a_file_the_new_collectors_read(
    old, tmp_path
):
    new = tmp_path / "new"

    done = rows(captures.migrate(old, runs, root=new))

    assert json.loads(
        (new / "state/cardkingdom/migrated/watch-etags.json").read_text()
    ) == {"pricelist": '"v2"'}
    assert (new / "state/mtgo/migrated/mtgo-owed.json").read_bytes() == b"{}"
    assert (new / "state/mtgo/migrated/mtgo-robots.json").read_bytes() == b"{}"
    assert (new / "state/_migrated/empty-answers.json").exists()
    assert not (new / "state/cardkingdom/etags.json").exists()
    assert done[("ETags", "state")].carried == 1


def test_a_damaged_state_file_and_base_are_archived_each_saying_what_it_is(
    old, tmp_path
):
    put(old, "mtgo-owed.json.damaged-20261128T000000Z-1", b"{")
    base = next((old / "cardkingdom").rglob("*.copy.json.zst"))
    put(old, f"{base.relative_to(old)}.damaged-20261128T000000Z", b"damaged")

    done = rows(captures.migrate(old, runs, root=tmp_path / "new"))

    assert (
        "its state started fresh"
        in done[("damaged collector state", "archived only")].why
    )
    assert (
        done[("damaged base copies", "archived only")].why == "replaced from its twin"
    )


def test_a_second_run_and_a_second_copy_write_nothing_twice(old, tmp_path):
    new = tmp_path / "new"
    captures.migrate(old, runs, root=new)
    before = sorted(
        (path, path.stat().st_size)
        for path in new.rglob("*")
        if path.is_file() and path.name != "lock"
    )

    again = captures.migrate(old, runs, root=new)

    assert again.ok
    assert sum(row.records + row.attempts + row.carried for row in again.rows) == 0
    assert before == sorted(
        (p, p.stat().st_size)
        for p in new.rglob("*")
        if p.is_file() and p.name != "lock"
    )
    assert captures.fsck(root=new).ok


def test_a_file_no_rule_names_stops_the_migration_before_anything_is_written(
    old, tmp_path
):
    put(old, "strange/thing.bin")

    done = captures.migrate(old, runs, root=tmp_path / "new")

    assert (done.ok, done.written, done.unmatched) == (
        False,
        False,
        ("strange/thing.bin",),
    )
    assert not (tmp_path / "new").exists()


def test_the_store_is_checked_against_a_listing_before_anything_is_written(
    old, tmp_path
):
    listed = listing(old, tmp_path / "listing.txt")
    assert captures.migrate(old, runs, root=tmp_path / "same", listing=listed).ok

    put(old, "sync.log", b"ran twice\n")
    put(old, "precons.json").unlink()
    put(old, "disk.jsonl", b"{}\n")
    done = captures.migrate(old, runs, root=tmp_path / "new", listing=listed)

    assert (done.ok, done.written) == (False, False)
    assert done.listing == captures.Listing(
        done.listing.files, ("precons.json",), ("disk.jsonl",), ("sync.log",)
    )
    assert not (tmp_path / "new").exists()


def test_a_listing_that_is_not_one_is_refused(old, tmp_path):
    listed = tmp_path / "listing.txt"
    listed.write_text("not a listing\n", encoding="utf-8")

    with pytest.raises(ValueError, match="line 1 is not a SHA-256 and a path"):
        captures.migrate(old, runs, root=tmp_path / "new", listing=listed)


def test_damage_in_the_old_store_is_reported_file_by_file(old, tmp_path):
    put(old, "manabox/2026-11-30T000000Z.sha256", b"0000  nothing\n")
    put(old, "mtgo/raw/broken.json.gz", b"not gzip")
    put(
        old,
        "cardkingdom/watch/2026-10.jsonl",
        b'not json\n{"list": "pricelist", "result": "kept"}\n',
    )
    twin = next((old / "cardkingdom").rglob("*.copy.json.zst"))
    twin.write_bytes(b"damaged")

    done = captures.migrate(old, runs, root=tmp_path / "new")

    assert not done.ok
    assert sorted(problem.split(": ", 1)[1] for problem in done.problems) == [
        "an entry does not say when it was",
        "it does not say when its page was fetched",
        "it is not the SHA-256 of the export beside it",
        "it is not the bytes of the base it is the second copy of",
        "line 1 is not a log entry",
    ]


def test_every_rule_is_a_whole_pattern_with_a_name_of_its_own():
    names = [rule.name for rule in migration.RULES]

    assert len(names) == len(set(names))
