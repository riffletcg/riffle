"""riffle build: parse, build, list, check, and read.

The legality table is also checked beside today's answers.
"""

import json
from contextlib import contextmanager
from datetime import UTC, datetime, timedelta
from functools import partial

import pytest

from riffle import build
from riffle.build import driver, manifests, stepping
from riffle.common import files
from riffle.db import catalog
from riffle.ingest.remote import scryfall_catalog
from riffle.store import postgres
from riffle.store.postgres import PostgresCatalog
from tests.build.conftest import small  # noqa: F401
from tests.build.support import KEY, RECORDED, priced, printings, recorded
from tests.cli.conftest import document, lines
from tests.conftest import invoke
from tests.providers.support import NOW

PUBLISHED = datetime(2026, 12, 2, 10, 5, 18, tzinfo=UTC)
ZEROS = [
    "missing cards: 0",
    "missing formats: 0",
    "extra cards: 0",
    "extra formats: 0",
    "changed: 0",
]
SOL = "11111111-1111-4111-8111-000000000001"
GOBLIN = "11111111-1111-4111-8111-000000000007"
DAY = timedelta(days=1)


@pytest.fixture
def stored(tmp_path):
    """A store with two days of the small project's prices."""
    priced(tmp_path, NOW - 2 * DAY, bolt=100, ring=2000)
    priced(tmp_path, NOW - DAY, bolt=150, lotus=900_000)
    return tmp_path


@pytest.fixture
def made(stored):
    """A data directory with one build of the small project, and the build's id."""
    return stored, document("build", "run", "--data-dir", str(stored))["build_id"]


@pytest.mark.usefixtures("small")
def test_run_builds_every_dataset_and_says_what_it_read_wrote_and_found(stored):
    printed = lines("build", "run", "--data-dir", str(stored))

    assert printed[0].startswith("build 2")
    assert printed[1:] == [
        "read 2 captures, wrote 2 tables",
        "catalog: 0 tests, 0 found something, current",
        "market: 2 tests, 0 found something, current",
    ]


@pytest.mark.usefixtures("small")
def test_run_prints_the_builds_manifest_as_one_json_document(stored):
    manifest = document("build", "run", "--data-dir", str(stored))

    assert manifest == build.manifest(manifest["build_id"], root=stored)
    assert [(each["dataset"], each["table"]) for each in manifest["tables"]] == [
        ("catalog", "names"),
        ("market", "prices"),
    ]


@pytest.mark.usefixtures("small")
def test_run_exits_3_when_a_gate_holds_a_dataset_and_says_which_build_is_still_read(
    made, monkeypatch
):
    root, first = made
    priced(root, NOW, bolt=-5)
    # A build is named by the second it started in, and this one starts in the same
    # second as the first.
    monkeypatch.setattr(
        build, "build", partial(driver.build, clock=lambda: NOW + 365 * DAY)
    )

    printed = lines("build", "run", "--data-dir", str(root), code=3)

    assert "hold: not_negative_prices_cents found 1 (values_out_of_domain)" in printed
    assert (
        printed[-1]
        == f"market: 2 tests, 1 found something, held, still read from {first}"
    )
    assert "catalog: 0 tests, 0 found something, current" in printed


@pytest.mark.usefixtures("small")
def test_run_builds_only_the_datasets_named_and_only_the_captures_before_a_day(stored):
    manifest = document(
        "build", "run", "market", "--until", "2026-12-01", "--data-dir", str(stored)
    )

    assert [each["table"] for each in manifest["tables"]] == ["prices"]
    assert len(manifest["inputs"]) == 1


@pytest.mark.usefixtures("small")
def test_run_fails_with_the_reason_when_there_is_nothing_to_build_or_no_such_dataset(
    stored, tmp_path
):
    empty = tmp_path / "empty"

    assert (
        "nothing to build from"
        in lines("build", "run", "--data-dir", str(empty), code=1)[0]
    )
    assert (
        "search"
        in lines("build", "run", "search", "--data-dir", str(stored), code=1)[0]
    )
    assert (
        invoke(
            "build", "run", "--until", "someday", "--data-dir", str(stored)
        ).exit_code
        == 2
    )


@pytest.mark.usefixtures("small")
def test_run_notes_a_capture_read_by_an_older_version_of_its_model(tmp_path):
    priced(tmp_path, NOW - 2 * DAY, key="units", bolt=1)
    priced(tmp_path, NOW - DAY, bolt=150)

    printed = lines("build", "run", "--data-dir", str(tmp_path))

    (note,) = [line for line in printed if line.startswith("note: ")]
    assert note.endswith("gained cents; lost units")
    assert note in lines("build", "parse", "--data-dir", str(tmp_path))


@pytest.mark.usefixtures("small")
def test_parse_names_each_capture_and_the_rows_it_became(stored):
    printed = lines("build", "parse", "--data-dir", str(stored))

    assert printed == [
        "example prices made 2026-11-30T12:00:00Z: prices__v2",
        "example prices made 2026-12-01T12:00:00Z: prices__v2",
        "2 captures parsed",
    ]
    found = document("build", "parse", "--data-dir", str(stored))
    assert [each["table"] for each in found["parsed"]] == ["prices__v2"] * 2
    assert len({each["shape"] for each in found["parsed"]}) == 1
    assert found["notices"] == []


@pytest.mark.usefixtures("small")
def test_parse_exits_1_and_names_the_feed_when_a_captures_shape_fits_no_model(stored):
    priced(stored, NOW, key="pennies", bolt=1)

    (refused,) = lines("build", "parse", "--data-dir", str(stored), code=1)

    assert refused.startswith("the capture of example prices made 2026-12-02T12:00:00Z")
    assert "prices__v2: cents is missing. prices__v1: units is missing." in refused


@pytest.mark.usefixtures("small")
def test_list_names_the_builds_and_what_each_is_current_for(made, tmp_path):
    root, first = made

    assert lines("build", "list", "--data-dir", str(root)) == [
        f"{first} (current for catalog, market)"
    ]
    assert document("build", "list", "--data-dir", str(root)) == {
        "builds": [first],
        "current": {"catalog": first, "market": first},
    }
    assert document("build", "list", "--data-dir", str(tmp_path / "empty")) == {
        "builds": [],
        "current": {},
    }


@pytest.mark.usefixtures("small")
def test_verify_makes_the_build_again_and_finds_it_the_same(made):
    root, first = made

    assert lines("build", "verify", first, "--data-dir", str(root)) == [
        f"build {first}: 0 tables differ in their rows, 0 in their bytes"
    ]
    found = document("build", "verify", first, "--data-dir", str(root))
    assert (found["build"], found["bytes"], found["content"], found["notes"]) == (
        first,
        [],
        [],
        [],
    )


@pytest.mark.usefixtures("small")
def test_verify_under_another_engine_notes_it_and_passes_where_only_the_files_differ(
    made, monkeypatch
):
    root, first = made
    path = root / "builds" / first / "manifest.json"
    kept = json.loads(path.read_text(encoding="utf-8"))
    kept["tables"][0]["sha256"] = "0" * 64
    files.write_json(path, kept)
    monkeypatch.setattr(
        manifests, "engine", lambda: kept["engine"] | {"pyarrow": "0.0.1"}
    )

    assert lines("build", "verify", first, "--data-dir", str(root)) == [
        "note: the engine is not the one the build was made with",
        "catalog.names: the file differs, as it may under another engine",
        f"build {first}: 0 tables differ in their rows, 1 in their bytes",
    ]


@pytest.mark.usefixtures("small")
def test_verify_exits_3_and_names_the_table_whose_rows_are_not_the_ones_kept(made):
    root, first = made
    path = root / "builds" / first / "manifest.json"
    kept = json.loads(path.read_text(encoding="utf-8"))
    kept["tables"][1]["content_sha256"] = kept["tables"][1]["sha256"] = "0" * 64
    files.write_json(path, kept)

    printed = lines("build", "verify", first, "--data-dir", str(root), code=3)

    assert "market.prices: the rows differ" in printed
    assert (
        printed[-1] == f"build {first}: 1 tables differ in their rows, 1 in their bytes"
    )


@pytest.mark.usefixtures("small")
def test_verify_and_manifest_fail_for_a_build_that_is_not_kept(stored):
    assert (
        "20200101T000000Z-none"
        in lines(
            "build",
            "verify",
            "20200101T000000Z-none",
            "--data-dir",
            str(stored),
            code=1,
        )[0]
    )
    assert (
        invoke(
            "build", "manifest", "20200101T000000Z-none", "--data-dir", str(stored)
        ).exit_code
        == 1
    )


@pytest.mark.usefixtures("small")
def test_manifest_prints_the_kept_manifest(made):
    root, first = made

    found = document("build", "manifest", first, "--data-dir", str(root))

    assert found == build.manifest(first, root=root)
    assert {dataset: said["current"] for dataset, said in found["quality"].items()} == {
        "catalog": first,
        "market": first,
    }


@pytest.mark.usefixtures("small")
def test_manifest_without_json_says_what_the_build_read_made_and_found(made):
    root, first = made
    kept = build.manifest(first, root=root)

    said = lines("build", "manifest", first, "--data-dir", root)

    assert said[0] == f"build {first}, made {kept['created']}"
    assert said[2] == f"read {len(kept['inputs'])} captures"
    assert said[3:-2] == [
        f"{each['dataset']}.{each['table']}: {each['rows']} rows, {each['bytes']} bytes"
        for each in kept["tables"]
    ]
    assert [line.split(":")[0] for line in said[-2:]] == ["catalog", "market"]
    assert all(line.endswith(", passed") for line in said[-2:])


@pytest.mark.usefixtures("small")
def test_read_prints_where_a_table_is_its_columns_and_its_first_rows(made):
    root, first = made

    printed = lines(
        "build",
        "read",
        "current",
        "market",
        "prices",
        "--limit",
        "2",
        "--data-dir",
        str(root),
    )

    assert printed == [
        f"{root / 'builds' / first / 'market' / 'prices.parquet'}: 3 rows",
        "name\tcents\tday\ttags",
        "bolt\t150\t2026-12-01\t['cheap']",
        "lotus\t900000\t2026-12-01\t['dear']",
    ]
    found = document(
        "build", "read", first, "catalog", "names", "--data-dir", str(root)
    )
    assert (found["rows"], found["columns"]) == (3, ["name", "first_seen"])
    assert found["first"][0] == {"name": "bolt", "first_seen": "2026-11-30T12:00:00Z"}


@pytest.mark.usefixtures("small")
def test_read_fails_for_a_table_the_build_does_not_hold(made):
    root, first = made

    assert (
        "cards"
        in lines(
            "build", "read", first, "catalog", "cards", "--data-dir", str(root), code=1
        )[0]
    )


def stepped(monkeypatch, **found):
    """Stand in for the second environment: record what was asked and answer as told."""
    asked = []

    def step(build_id, steps, venv, *, root=None):
        asked.append((build_id, dict(steps), venv, root))
        engine = {"duckdb": "2.0.1", "pyarrow": "26.0.1"}
        return stepping.Stepped(build_id, engine, engine | dict(steps), **found)

    monkeypatch.setattr(stepping, "step", step)
    return asked


@pytest.mark.usefixtures("small")
def test_step_remakes_the_current_build_with_the_libraries_named_and_says_what_differed(
    made, tmp_path, monkeypatch
):
    root, first = made
    asked = stepped(monkeypatch, bytes=("catalog.names", "market.prices"), content=())
    venv = tmp_path / "venv"

    printed = lines(
        "build", "step", "pyarrow==26.0.0", "--venv", str(venv), "--data-dir", str(root)
    )

    assert asked == [(first, {"pyarrow": "26.0.0"}, venv, root)]
    assert printed == [
        "pyarrow: 26.0.1 to 26.0.0",
        "catalog.names: the file differs, as it may under another engine",
        "market.prices: the file differs, as it may under another engine",
        f"build {first}: 0 tables differ in their rows, 2 in their bytes",
    ]


@pytest.mark.usefixtures("small")
def test_step_exits_3_when_a_tables_rows_differ_under_the_other_engine(
    made, tmp_path, monkeypatch
):
    root, first = made
    stepped(monkeypatch, bytes=("market.prices",), content=("market.prices",))

    found = document(
        "build",
        "step",
        "duckdb==2.0.0",
        "--venv",
        str(tmp_path / "v"),
        "--build",
        first,
        "--data-dir",
        str(root),
        code=3,
    )

    assert found["content"] == ["market.prices"]
    assert (found["made_with"]["duckdb"], found["again_with"]["duckdb"]) == (
        "2.0.1",
        "2.0.0",
    )


def test_step_refuses_what_is_not_a_library_at_one_version_and_a_store_with_no_build(
    tmp_path,
):
    venv = str(tmp_path / "venv")

    refused = lines(
        "build", "step", "duckdb", "--venv", venv, "--data-dir", str(tmp_path), code=1
    )
    assert refused == [
        "'duckdb' is not a library at one version, such as duckdb==2.0.0"
    ]
    none = lines(
        "build",
        "step",
        "duckdb==2.0.0",
        "--venv",
        venv,
        "--data-dir",
        str(tmp_path),
        code=1,
    )
    assert none == ["no build is current, so there is nothing to make again"]
    assert (
        invoke("build", "step", "duckdb==2.0.0", "--data-dir", str(tmp_path)).exit_code
        == 2
    )


def test_contracts_check_passes_on_the_schema_files_the_checkout_holds():
    assert lines("build", "contracts", "--check") == [
        "80 schemas are what the project declares"
    ]


def test_contracts_writes_a_file_a_table_and_check_exits_3_when_one_has_drifted(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(files, "CONTRACTS", tmp_path)

    assert lines("build", "contracts") == [f"wrote 80 schemas in {tmp_path / 'tables'}"]
    assert lines("build", "contracts", "--check") == [
        "80 schemas are what the project declares"
    ]
    (tmp_path / "tables" / "catalog.items.json").write_text("{}", encoding="utf-8")
    (tmp_path / "tables" / "catalog.sets.json").unlink()

    printed = lines("build", "contracts", "--check", code=3)

    assert len(printed) == 3
    assert any("catalog.items" in line for line in printed[:2])
    assert any("catalog.sets" in line for line in printed[:2])
    assert (
        printed[-1]
        == "the schema files are not what the project declares; riffle build contracts "
        "writes them"
    )


# The legality table beside the answers of the code it replaces.


@pytest.fixture(scope="module")
def built():
    """A data directory with one build of the recorded bulk file."""
    return recorded()[0]


@pytest.fixture
def today(pg, monkeypatch):
    """Today's catalog over the test database.

    Call it with a bulk file's printings to load them.
    """

    @contextmanager
    def open_catalog():
        yield PostgresCatalog(pg)

    monkeypatch.setattr(postgres, "open_catalog", open_catalog)
    return lambda cards: catalog.load(
        pg, scryfall_catalog.build(cards, [], PUBLISHED), aliases={}
    )


@pytest.mark.postgres
def test_compare_passes_when_the_table_and_today_agree_on_every_card_and_format(
    built, today
):
    today(printings())

    printed = lines("build", "compare", "--key", str(KEY), "--data-dir", str(built))

    assert printed[0] == f"build {recorded()[1].id}"
    assert (
        printed[1]
        == "read scryfall bulk/default_cards made 2026-12-02T10:05:18.123000Z, sha256 "
        f"{RECORDED.stem}"
    )
    assert printed[2] == "today's catalog holds the file of 2026-12-02"
    assert printed[3:] == [
        "compared 70 statuses",
        *ZEROS,
        "answer key: 7 of 7 right in both",
    ]


@pytest.mark.postgres
def test_compare_prints_one_json_document_and_nothing_else(built, today):
    today(printings())

    found = document("build", "compare", "--key", str(KEY), "--data-dir", str(built))

    assert found["ok"] is True
    assert found["compared"] == 70
    assert found["inputs"][0]["sha256"] == RECORDED.stem
    assert [
        found[name]
        for name in ("missing_cards", "missing_formats", "extra_cards", "extra_formats")
    ] == [[]] * 4
    assert {
        "card": "Sol Ring",
        "format": "EDH",
        "status": "legal",
        "today": "legal",
        "built": "legal",
    } in found["answers"]


@pytest.mark.postgres
def test_compare_reads_the_build_it_is_given_by_id(built, today):
    today(printings())

    found = document(
        "build", "compare", "--build", recorded()[1].id, "--data-dir", str(built)
    )

    assert (found["build"], found["ok"]) == (recorded()[1].id, True)


@pytest.mark.postgres
def test_compare_counts_missing_cards_and_missing_formats_apart_and_exits_3(
    built, today
):
    cards = printings()
    # Today knows a card the table lacks, and a format for a card the table holds.
    cards.append(
        cards[0] | {"id": "p-crow", "oracle_id": "o-crow", "name": "Storm Crow"}
    )
    cards[0]["legalities"]["oldschool"] = "legal"
    today(cards)

    printed = lines("build", "compare", "--data-dir", str(built), code=3)

    assert printed[3:] == [
        "compared 70 statuses",
        "missing cards: 1",
        "  o-crow",
        "missing formats: 1",
        f"  {SOL} oldschool",
        "extra cards: 0",
        "extra formats: 0",
        "changed: 0",
    ]


@pytest.mark.postgres
def test_compare_counts_what_only_the_table_has_and_what_changed(built, today):
    cards = [card for card in printings() if card["name"] != "Goblin"]
    for card in cards:
        del card["legalities"]["penny"]
    cards[0]["legalities"]["commander"] = "banned"
    today(cards)

    found = document("build", "compare", "--data-dir", str(built), code=3)

    assert found["ok"] is False
    assert found["extra_cards"] == [GOBLIN]
    assert len(found["extra_formats"]) == 6
    assert [SOL, "penny"] in found["extra_formats"]
    assert found["changed"] == [[SOL, "commander", "banned", "legal"]]
    assert found["compared"] == 6 * 9


@pytest.mark.postgres
def test_compare_exits_3_when_an_answer_in_the_key_is_wrong_in_either_system(
    built, today, tmp_path
):
    today(printings())
    key = tmp_path / "key.toml"
    key.write_text(
        '[[answers]]\ncard = "Sol Ring"\nformat = "vintage"\nstatus = "legal"\n',
        encoding="utf-8",
    )

    printed = lines(
        "build", "compare", "--key", str(key), "--data-dir", str(built), code=3
    )

    assert printed[-2:] == [
        "answer key: 0 of 1 right in both",
        "  Sol Ring in vintage: the key says legal, today restricted, the table "
        "restricted",
    ]


@pytest.mark.postgres
def test_compare_fails_when_no_build_is_kept_or_the_key_cannot_be_read(
    built, today, tmp_path
):
    today(printings())
    key = tmp_path / "key.toml"
    key.write_text("answers = 3\n", encoding="utf-8")

    assert (
        "it is not an answer key"
        in lines(
            "build", "compare", "--key", str(key), "--data-dir", str(built), code=1
        )[0]
    )
    assert lines("build", "compare", "--data-dir", str(tmp_path / "none"), code=1) != []


def test_compare_needs_a_catalog_that_can_list_its_cards(built, opened):
    printed = lines("build", "compare", "--data-dir", str(built), code=1)

    assert printed == [
        "today's catalog cannot list its cards, so there is nothing to compare with"
    ]
