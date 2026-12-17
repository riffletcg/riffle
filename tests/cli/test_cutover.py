"""riffle cutover: every reader has its replacement.

The status says what each move waits on.
"""

import json
from datetime import timedelta

from riffle import config
from riffle.captures import places
from riffle.captures.log import Attempt
from riffle.captures.writing import MIGRATION, Writer
from riffle.cli.cutover import _commands
from riffle.common import files, hashing, times
from riffle.jobs import cutover, tools
from tests.cli.conftest import lines, riffle
from tests.cli.test_jobs import TABLE
from tests.providers.support import NOW
from tests.unit.captures.test_shadow import PACKED, URL, record
from tests.unit.jobs.support import Tools

FEED = "cardkingdom/pricelist"


def test_every_reader_of_the_earlier_system_has_a_command_that_replaces_it():
    commands = _commands()

    assert {
        each.command for each in cutover.READERS if each.command not in commands
    } == set()


def test_every_earlier_command_still_works_beside_its_replacement():
    commands = _commands()

    assert {
        each.name for each in cutover.READERS if each.name.startswith("riffle ")
    } <= commands


def test_before_the_shadow_has_evidence_every_reader_waits_and_the_status_exits_3(
    tmp_path,
):
    result = riffle("cutover", "status", "--data-dir", tmp_path, "--json")

    assert result.exit_code == 3, result.output
    said = json.loads(result.output)
    assert said["readers"]["riffle legal"]["waits"] == [
        "the search dataset has not been built",
        "the catalog dataset has not been built",
        "the private dataset has not been built",
    ]
    assert said["collectors"] == {}


def test_a_reader_asked_to_move_too_early_fails_with_exit_1_naming_what_it_waits_on(
    tmp_path,
):
    result = riffle("cutover", "move-reader", "riffle legal", "--data-dir", tmp_path)

    assert result.exit_code == 1
    assert (
        "riffle legal cannot move yet: the search dataset has not been built"
        in result.output
    )
    assert cutover.read(tmp_path) is None


def test_an_unknown_reader_is_asked_wrongly_and_exits_2(tmp_path):
    assert (
        riffle(
            "cutover", "move-reader", "riffle nothing", "--data-dir", tmp_path
        ).exit_code
        == 2
    )


def earlier_kept(root, body: bytes) -> None:
    """Write the earlier system's log of an hour before and of the fetch.

    It is written as the migration brings it in.
    """
    with Writer(files.layout(root), "cardkingdom", places.PUBLIC, MIGRATION) as writer:
        before, after = NOW - timedelta(hours=1), NOW + timedelta(seconds=1)
        writer.attempt(
            Attempt("cardkingdom", "pricelist", before, before, "unchanged", MIGRATION)
        )
        writer.attempt(
            Attempt(
                "cardkingdom",
                "pricelist",
                after,
                after,
                "list",
                MIGRATION,
                sha256=hashing.sha256(body),
            )
        )


def test_the_shadow_reads_in_the_day_compares_and_the_status_has_evidence_for_the_feed(
    tmp_path, monkeypatch
):
    record(
        tmp_path / "kept",
        "cardkingdom",
        NOW,
        URL,
        body=PACKED,
        headers=[("Content-Encoding", "gzip")],
    )
    earlier_kept(tmp_path / "data", PACKED)
    monkeypatch.setattr(
        cutover, "feeds", lambda datasets, root: {each: {FEED} for each in datasets}
    )
    # The status counts 14 days from the shadow's day, so it is read the day after.
    monkeypatch.setattr(times, "now", lambda: NOW + timedelta(days=1))
    where = ("--data-dir", tmp_path / "data")
    before = riffle("cutover", "status", *where)

    shadow = riffle(
        "cutover", "shadow", "--from", tmp_path / "kept", "--day", "2026-12-02", *where
    )
    status = riffle("cutover", "status", *where)

    assert f"{FEED}: the shadow has no evidence for it" in before.output
    assert shadow.exit_code == 0, shadow.output
    assert shadow.output.splitlines() == [
        "cardkingdom 2026-12-02: read 1, kept 1 captures and 1 attempts",
        "2026-12-02: 1 feeds compared, 1 clean publishes, 0 differences unexplained",
    ]
    assert cutover.evidence(tmp_path / "data")[FEED].clean == (NOW,)
    assert "the shadow has no evidence" not in status.output
    assert (
        f"{FEED}: 14 days have not passed since 2026-12-02T00:00:00Z" in status.output
    )
    assert f"{FEED}: its offline replay has not passed" in status.output


def test_the_shadow_exits_3_on_a_difference_no_one_has_explained(tmp_path):
    record(
        tmp_path / "kept",
        "cardkingdom",
        NOW,
        URL,
        body=PACKED,
        headers=[("Content-Encoding", "gzip")],
    )
    earlier_kept(tmp_path / "data", b"the body the earlier system decoded")

    where = ("--data-dir", tmp_path / "data")

    shadow = riffle(
        "cutover", "shadow", "--from", tmp_path / "kept", "--day", "2026-12-02", *where
    )

    assert shadow.exit_code == 3, shadow.output
    assert (
        f"{FEED}: kept by the platform only, at 2026-12-02T12:00:00Z, sha256 "
        in shadow.output
    )
    assert cutover.evidence(tmp_path / "data")[FEED].differences == (NOW,)


def test_a_collector_moves_and_comes_back_through_the_commands(tmp_path, monkeypatch):
    import riffle.cli.cutover as command

    config, installed = tmp_path / "config.toml", []
    monkeypatch.setattr(command, "_config", lambda: config)
    monkeypatch.setattr(
        command,
        "_installer",
        lambda *_given: lambda moved: installed.append(sorted(moved.collectors)),
    )
    (tmp_path / "cutover").mkdir()
    (tmp_path / "cutover" / cutover.EVIDENCE).write_text(
        '[{"feed": "tcgcsv/prices", "started": "2026-01-01T00:00:00Z", "replayed": '
        "true}]",
        encoding="utf-8",
    )

    moved = riffle("cutover", "move-collector", "tcgcsv", "--data-dir", tmp_path)
    status = riffle("cutover", "status", "--data-dir", tmp_path)
    back = riffle("cutover", "back", "tcgcsv", "--data-dir", tmp_path)

    assert moved.exit_code == 0, moved.output
    assert "collector tcgcsv: moved" in status.output.splitlines()
    assert back.exit_code == 0, back.output
    assert installed == [["tcgcsv"], []]
    assert "skip = []" in config.read_text(encoding="utf-8")
    assert cutover.read(tmp_path).gaps[0]["source"] == "tcgcsv"


def test_a_collector_s_move_installs_the_platform_s_units_and_skips_the_earlier_one(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(tools, "run", Tools())
    table = tmp_path / "jobs.toml"
    table.write_text(TABLE, encoding="utf-8")
    units = tmp_path / "units"
    (tmp_path / "cutover").mkdir()
    (tmp_path / "cutover" / cutover.EVIDENCE).write_text(
        '[{"feed": "tcgcsv/prices", "started": "2026-01-01T00:00:00Z", "replayed": '
        "true}]",
        encoding="utf-8",
    )

    said = lines(
        "cutover",
        "move-collector",
        "tcgcsv",
        "--table",
        table,
        "--units",
        units,
        "--data-dir",
        tmp_path,
    )

    assert said == [
        "tcgcsv is collected by the platform now, and skipped by the earlier system"
    ]
    assert any(units.iterdir())
    assert 'skip = ["tcgcsv"]' in config.config_path().read_text(encoding="utf-8")


def test_a_reader_that_has_moved_names_what_replaces_it(tmp_path, monkeypatch):
    monkeypatch.setattr(cutover, "move_reader", lambda *_given: None)

    said = lines("cutover", "move-reader", "riffle decks", "--data-dir", tmp_path)

    assert said == ["riffle decks has moved; use riffle lists show"]
