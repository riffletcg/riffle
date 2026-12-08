"""The driver over a small project.

A build is kept whole, judged by dataset, moved to once, and made again.
"""

import json
import os
from datetime import UTC, date, datetime, timedelta
from pathlib import Path

import pyarrow.parquet as pq
import pytest

from riffle import build, curation
from riffle.build import contracts, driver, manifests
from riffle.common import files, locks
from riffle.common.errors import Locked, Unreadable
from riffle.jobs import standing
from riffle.jobs.settings import Settings
from tests.build.support import listed, priced
from tests.providers.support import NOW
from tests.unit.build.test_inputs import set_aside
from tests.unit.jobs import support as timers

DAY = timedelta(days=1)
HOUR = timedelta(hours=1)
FIRST = "20261202T120000Z"
pytestmark = pytest.mark.usefixtures("small")


def made(root, at=NOW, **more) -> build.Build:
    return build.build(root=root, clock=lambda: at, **more)


@pytest.fixture
def stored(tmp_path):
    """A store with two days of prices."""
    priced(tmp_path, NOW - 2 * DAY, bolt=100, ring=2000)
    priced(tmp_path, NOW - DAY, bolt=150, lotus=900_000)
    return tmp_path


def test_a_build_is_a_folder_of_each_datasets_tables_a_manifest_and_dbts_own_files(
    stored,
):
    done = made(stored)

    kept = sorted(
        str(path.relative_to(done.path))
        for path in done.path.rglob("*")
        if path.is_file()
    )
    assert kept == [
        "catalog/names.parquet",
        "dbt/manifest.json",
        "dbt/run_results.json",
        "dbt/test_results.json",
        "manifest.json",
        "market/prices.parquet",
    ]
    assert done.path == stored / "builds" / done.id
    assert [(table.dataset, table.table, table.rows) for table in done.tables] == [
        ("catalog", "names", 3),
        ("market", "prices", 3),
    ]


def test_the_tables_hold_what_the_models_make_of_every_capture_in_order(stored):
    made(stored)

    assert build.read("current", "market", "prices", root=stored).to_pylist() == [
        {"name": "bolt", "cents": 150, "day": date(2026, 12, 1), "tags": ["cheap"]},
        {"name": "lotus", "cents": 900_000, "day": date(2026, 12, 1), "tags": ["dear"]},
        {"name": "ring", "cents": 2000, "day": date(2026, 11, 30), "tags": ["dear"]},
    ]
    names = build.read("current", "catalog", "names", root=stored).to_pylist()
    assert names[0] == {
        "name": "bolt",
        "first_seen": datetime(2026, 11, 30, 12, tzinfo=UTC),
    }


def test_a_build_is_named_by_when_it_started_and_the_commit_of_its_code(stored):
    done = made(stored)

    assert done.id == f"{FIRST}-{manifests.commit()}"
    assert build.builds(root=stored) == [done.id]


def test_outside_a_checkout_a_build_is_named_by_the_version_of_its_code(
    stored, monkeypatch
):
    monkeypatch.setattr(manifests, "commit", lambda *_folder: "")

    assert made(stored).id.startswith(f"{FIRST}-0.")


def test_the_manifest_names_the_captures_the_code_the_engine_and_the_tables(stored):
    done = made(stored)

    said = build.manifest(done.id, root=stored)
    assert said["build_id"] == done.id
    assert said["created"] == "2026-12-02T12:00:00Z"
    assert [each["stamp"] for each in said["inputs"]] == [
        "2026-11-30T12:00:00Z",
        "2026-12-01T12:00:00Z",
    ]
    assert [each["sha256"] for each in said["inputs"]] == [
        capture.sha256 for capture in done.inputs
    ]
    assert all(len(each["shape"]) == 64 for each in said["inputs"])
    assert said["engine"] == manifests.engine()
    assert said["environment"]["threads"] == 1
    assert said["parquet"] == build.export.SETTINGS
    assert said["curation"]["sha256"] == manifests.curated()["sha256"]
    assert said["matching"] == [
        {"source": "example", "ids": 3, "matched": 3, "unmatched": 0, "ambiguous": 0}
    ]
    (prices,) = [table for table in said["tables"] if table["table"] == "prices"]
    assert prices == {
        "dataset": "market",
        "table": "prices",
        "path": "market/prices.parquet",
        "rows": 3,
        "bytes": (done.path / "market" / "prices.parquet").stat().st_size,
        "sha256": done.tables[1].sha256,
        "content_sha256": done.tables[1].content_sha256,
        "schema_version": 2,
    }


def test_the_manifest_names_the_image_a_build_ran_in(stored, monkeypatch):
    monkeypatch.setenv("RIFFLE_IMAGE", "registry.example/riffle@sha256:abc")

    done = made(stored)

    assert (
        build.manifest(done.id, root=stored)["environment"]["image"]
        == "registry.example/riffle@sha256:abc"
    )


def test_each_table_is_written_with_the_schema_its_contract_gives(stored):
    done = made(stored)

    for model in driver.declared().released():
        found = pq.read_schema(
            build.where(done.id, model.dataset, model.name, root=stored)
        )
        assert found.equals(contracts.schema(model), check_metadata=True), model.name


def test_two_builds_of_the_same_captures_have_the_same_bytes(stored):
    first = made(stored)
    second = made(stored, NOW + HOUR)

    assert first.id != second.id
    assert [table.sha256 for table in first.tables] == [
        table.sha256 for table in second.tables
    ]
    assert [table.content_sha256 for table in first.tables] == [
        table.content_sha256 for table in second.tables
    ]
    for table in first.tables:
        assert (first.path / table.path).read_bytes() == (
            second.path / table.path
        ).read_bytes()


@pytest.fixture
def moves(monkeypatch):
    """Every time something is renamed onto ``current``."""
    seen = []
    replace = os.replace

    def watched(old, new):
        if Path(new).name == "current":
            seen.append(Path(new))
        replace(old, new)

    monkeypatch.setattr(os, "replace", watched)
    return seen


def test_current_is_one_link_moved_once_a_build(stored, moves):
    first = made(stored)
    link = stored / "builds" / "current"
    assert link.is_symlink() and str(link.readlink()) == f".served/{first.id}"
    second = made(stored, NOW + HOUR)

    assert moves == [link, link]
    assert str(link.readlink()) == f".served/{second.id}"
    assert build.served(root=stored) == {"catalog": second.id, "market": second.id}
    assert second.current == {"catalog": second.id, "market": second.id}
    assert build.current("market", root=stored) == second.id


def test_a_failed_gate_holds_its_dataset_on_the_build_before_and_the_others_move_on(
    stored,
):
    first = made(stored)
    priced(stored, NOW, bolt=-5, mox=70_000)

    second = made(stored, NOW + HOUR)

    assert second.held == ("market",)
    assert second.quality["market"].held and not second.quality["catalog"].held
    assert second.current == {"catalog": second.id, "market": first.id}
    assert build.served(root=stored) == {"catalog": second.id, "market": first.id}
    assert (
        "mox"
        in build.read("current", "catalog", "names", root=stored)
        .column("name")
        .to_pylist()
    )
    assert (
        "mox"
        not in build.read("current", "market", "prices", root=stored)
        .column("name")
        .to_pylist()
    )
    # The held tables are kept with their build, where a person can read what went
    # wrong.
    held = build.read(second.id, "market", "prices", root=stored).to_pylist()
    assert held[0]["cents"] == -5


def test_the_manifest_says_what_each_gate_found_and_the_build_each_dataset_comes_from(
    stored,
):
    first = made(stored)
    priced(stored, NOW, bolt=-5, lotus=5_000_000)

    second = made(stored, NOW + HOUR)

    quality = build.manifest(second.id, root=stored)["quality"]
    assert quality["catalog"] == {
        "tests": 0,
        "findings": [],
        "held": False,
        "current": second.id,
    }
    assert quality["market"]["held"] is True
    assert quality["market"]["current"] == first.id
    assert quality["market"]["tests"] == 2
    assert [
        (
            found["test"],
            found["gate"],
            found["dimension"],
            found["level"],
            found["failures"],
        )
        for found in quality["market"]["findings"]
    ] == [
        ("modest_prices_cents", "match_rate_fell", "accuracy", "warn", 1),
        ("not_negative_prices_cents", "values_out_of_domain", "validity", "hold", 1),
    ]


def test_a_failed_gate_at_warn_is_said_and_holds_nothing(stored):
    priced(stored, NOW, lotus=5_000_000)

    done = made(stored)

    assert done.held == ()
    assert [found.level for found in done.quality["market"].findings] == ["warn"]
    assert build.current("market", root=stored) == done.id


def test_a_build_whose_every_dataset_is_held_does_not_move_current_at_all(
    stored, moves
):
    first = made(stored)
    priced(stored, NOW, bolt=-5)

    second = made(stored, NOW + HOUR, datasets=["market"])

    assert second.held == ("market",)
    assert len(moves) == 1
    assert build.served(root=stored) == {"catalog": first.id, "market": first.id}
    assert second.current == {"catalog": first.id, "market": first.id}


def test_a_first_build_that_is_held_leaves_nothing_current(tmp_path):
    priced(tmp_path, NOW - DAY, bolt=-5)

    done = made(tmp_path)

    assert done.held == ("market",)
    assert done.current == {"catalog": done.id, "market": None}
    assert build.current("market", root=tmp_path) is None
    with pytest.raises(Unreadable, match="no build is current for market"):
        build.read("current", "market", "prices", root=tmp_path)


def test_a_build_of_one_dataset_writes_and_moves_only_that_one(stored):
    first = made(stored)
    priced(stored, NOW, mox=70_000)

    second = made(stored, NOW + HOUR, datasets=["catalog"])

    assert [table.dataset for table in second.tables] == ["catalog"]
    assert list(second.quality) == ["catalog"]
    assert build.served(root=stored) == {"catalog": second.id, "market": first.id}
    assert not (second.path / "market").exists()


def test_a_dataset_the_project_does_not_release_is_refused_by_name(stored):
    with pytest.raises(build.Unknown) as refused:
        made(stored, datasets=["catalog", "search"])

    assert (
        str(refused.value)
        == "no dataset is named search; the datasets are catalog, market"
    )
    assert build.builds(root=stored) == []


def test_a_capture_whose_shape_changed_is_refused_by_name_and_no_build_is_kept(stored):
    first = made(stored)
    priced(stored, NOW, key="pence", bolt=3)

    with pytest.raises(build.ShapeChanged) as refused:
        made(stored, NOW + HOUR)

    assert "the capture of example prices made 2026-12-02T12:00:00Z" in str(
        refused.value
    )
    assert "prices__v2: cents is missing. prices__v1: units is missing." in str(
        refused.value
    )
    assert build.builds(root=stored) == [first.id]
    assert build.served(root=stored) == {"catalog": first.id, "market": first.id}
    assert sorted(path.name for path in (stored / "builds").iterdir()) == [
        ".served",
        first.id,
        "current",
        "lock",
    ]


def test_an_older_shape_is_read_by_its_model_version_and_the_change_is_noted(
    tmp_path,
):
    priced(tmp_path, NOW - 2 * DAY, key="units", bolt=1, ring=20)
    priced(tmp_path, NOW - DAY, bolt=150)

    done = made(tmp_path)

    prices = {
        row["name"]: row["cents"]
        for row in build.read(done.id, "market", "prices", root=tmp_path).to_pylist()
    }
    assert prices == {"bolt": 150, "ring": 2000}
    (notice,) = done.notices
    assert notice.endswith("gained cents; lost units")
    assert build.manifest(done.id, root=tmp_path)["notices"] == [notice]


def linked(curated: Path) -> None:
    """Point a curation folder at each of the checkout's files a build reads.

    A test can then add its own.
    """
    for name in (
        "games",
        "quality.toml",
        "sources",
        "formats",
        "currencies.toml",
        "vendors.toml",
        "conditions.toml",
        "archetypes",
    ):
        (curated / name).symlink_to(curation.reading.ROOT / name)


def test_a_capture_curation_sets_aside_is_not_read(stored, tmp_path):
    priced(stored, NOW, bolt=-5)
    curated = tmp_path / "curated"
    curated.mkdir()
    linked(curated)
    set_aside(curated, build.chosen(driver.declared().feeds, root=stored)[-1])

    done = made(stored, curated=curated)

    assert done.held == ()
    assert len(done.inputs) == 2
    assert (
        build.manifest(done.id, root=stored)["curation"]["sha256"]
        != manifests.curated()["sha256"]
    )


def test_a_build_can_stop_at_the_captures_made_before_a_time(stored):
    done = made(stored, until=NOW - DAY)

    assert len(done.inputs) == 1
    assert build.read(done.id, "catalog", "names", root=stored).column(
        "name"
    ).to_pylist() == ["bolt", "ring"]


def test_a_store_with_nothing_to_read_is_no_build(tmp_path):
    with pytest.raises(build.NoInput, match="there is nothing to build from"):
        made(tmp_path)

    assert build.builds(root=tmp_path) == []
    assert build.served(root=tmp_path) == {}


def test_a_model_that_breaks_its_contract_fails_the_build_and_leaves_none(stored):
    listed(stored, NOW, [{"name": None, "cents": 1}, {"name": "bolt", "cents": 2}])

    with pytest.raises(build.Failed) as failed:
        made(stored)

    assert str(failed.value).startswith("the transformation did not build: ")
    assert "names: " in str(failed.value)
    assert build.builds(root=stored) == []
    assert not list((stored / "builds").glob(".*.partial"))


def test_a_build_is_never_written_twice(stored):
    made(stored)

    with pytest.raises(
        build.Failed, match="is already a build; a build is never written twice"
    ):
        made(stored)


def test_two_builds_never_run_at_once(stored):
    with locks.lock(files.layout(stored).builds / "lock"), pytest.raises(Locked):
        made(stored)

    assert build.builds(root=stored) == []


def test_a_kept_build_made_again_is_the_same_file_for_file(stored):
    done = made(stored)
    priced(stored, NOW, bolt=-5)

    found = build.verify(done.id, root=stored)

    assert found == build.Verified(done.id, manifests.engine(), (), (), ())
    assert found.ok
    assert build.builds(root=stored) == [done.id]
    assert not list((stored / "builds").glob(".verify-*"))


def test_under_another_engine_the_rows_are_compared_and_the_bytes_are_only_said(
    stored, monkeypatch
):
    done = made(stored)
    monkeypatch.setattr(
        manifests,
        "engine",
        lambda: build.manifest(done.id, root=stored)["engine"] | {"pyarrow": "0"},
    )
    monkeypatch.setitem(build.export.SETTINGS, "use_dictionary", False)

    found = build.verify(done.id, root=stored)

    assert found.notes == (
        "the engine is not the one the build was made with",
        "the parquet is not the one the build was made with",
    )
    assert found.bytes == ("catalog.names", "market.prices")
    assert found.content == ()
    assert found.ok


def test_a_table_whose_rows_differ_is_named(stored):
    done = made(stored)
    path = done.path / "manifest.json"
    said = json.loads(path.read_text(encoding="utf-8"))
    said["tables"][1]["content_sha256"] = "0" * 64
    said["tables"][0]["sha256"] = "0" * 64
    said["tables"].append(said["tables"][0] | {"table": "gone"})
    files.write_json(path, said)

    found = build.verify(done.id, root=stored)

    assert found.content == ("catalog.gone", "market.prices")
    assert found.bytes == ("catalog.gone", "catalog.names")
    assert not found.ok


def test_bytes_that_differ_where_nothing_changed_are_a_failure(stored):
    done = made(stored)
    path = done.path / "manifest.json"
    said = json.loads(path.read_text(encoding="utf-8"))
    said["tables"][0]["sha256"] = "0" * 64
    files.write_json(path, said)

    found = build.verify(done.id, root=stored)

    assert (found.bytes, found.content, found.notes) == (("catalog.names",), (), ())
    assert not found.ok


def test_curation_that_changed_since_is_noted(stored, tmp_path):
    done = made(stored)
    curated = tmp_path / "curated"
    curated.mkdir()
    linked(curated)

    found = build.verify(done.id, root=stored, curated=curated)

    assert found.notes == ("the curation is not the one the build was made with",)
    assert found.ok


def test_any_table_of_any_build_is_read_by_its_build_its_dataset_and_its_name(stored):
    first = made(stored)
    priced(stored, NOW, mox=70_000)
    second = made(stored, NOW + HOUR)

    assert build.read(first.id, "catalog", "names", root=stored).num_rows == 3
    assert build.read(second.id, "catalog", "names", root=stored).num_rows == 4
    assert build.read("current", "catalog", "names", root=stored).num_rows == 4
    assert (
        build.where("current", "market", "prices", root=stored)
        == (stored / "builds" / second.id / "market" / "prices.parquet").resolve()
    )


def test_a_build_a_dataset_or_a_table_that_is_not_kept_is_said_to_be_missing(stored):
    done = made(stored)

    with pytest.raises(Unreadable, match="build 20200101T000000Z-none is not kept"):
        build.read("20200101T000000Z-none", "catalog", "names", root=stored)
    with pytest.raises(Unreadable, match="or it has no search dataset"):
        build.read(done.id, "search", "names", root=stored)
    with pytest.raises(Unreadable, match="the build has no such table"):
        build.read(done.id, "catalog", "prices", root=stored)
    with pytest.raises(Unreadable, match="is not kept"):
        build.manifest("20200101T000000Z-none", root=stored)
    with pytest.raises(Unreadable, match="is not kept"):
        build.manifest(".served", root=stored)


def test_parse_reads_every_capture_a_build_would_and_keeps_each_parsed_form(stored):
    parsed = build.parse(root=stored)

    assert [each.table for each in parsed] == ["prices__v2", "prices__v2"]
    assert all(each.path.is_file() for each in parsed)
    assert build.parse([], root=stored) == []


def test_the_machines_status_names_the_newest_build_from_its_manifest(stored):
    made(stored)
    newest = made(stored, NOW + HOUR)

    said = standing.status(
        timers.table(stored), Settings(), root=stored, now=NOW + 2 * HOUR
    )

    assert said.build == {
        "build": newest.id,
        "made": "2026-12-02T13:00:00Z",
        "code": build.manifest(newest.id, root=stored)["code"],
    }
    assert f"build: {newest.id}, made 2026-12-02T13:00:00Z" in standing.lines(said)
