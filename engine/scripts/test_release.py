"""The behaviours release goes through the platform's release step.

It is paired with a real catalog release.

Run from the repository's root:
`uv run python -m pytest engine/scripts/test_release.py --no-cov`. The tests of the
golden catalog run the checkout's own parser through Cargo.
"""

import json
import re
import sys
from datetime import UTC, datetime
from pathlib import Path

import pyarrow as pa
import pyarrow.parquet as pq
import pytest
from jsonschema import Draft202012Validator

from riffle.common import hashing
from riffle.releases import publishing, staging, validation
from tests.unit.releases.support import CODE, IMAGE_NAME, PLATFORM, here

sys.path.insert(0, str(Path(__file__).parent))
import release

RAN = {
    "image": IMAGE_NAME,
    "threads": 1,
    "platform": PLATFORM,
    "code": {
        "repository": "https://github.com/riffletcg/riffle",
        "tag": CODE["tag"],
        "commit": CODE["commit"],
    },
    "engines": {"riffle-engine": "0.1.0"},
}
CREATED = datetime(2026, 12, 2, 13, 0, tzinfo=UTC)
BOLT = "312d8960-d4db-51bb-ad0f-3e32d7744b4f"
ISLAND = "e4eaa8d1-325c-5b78-a106-684a9e487fa8"
MOUNTAIN = "6249d41d-59e0-5489-8047-7ea075838c63"
HAND_WRITTEN = {BOLT, ISLAND, MOUNTAIN}
"""The golden items with a hand-written behaviour in engine/behaviours/mtg."""
SOL_RING = "268a79bb-a878-5926-8b86-3af97d552149"
LANGUAGE = json.loads(
    (release.ROOT / "engine/contracts/behaviours/behaviour.schema.json").read_text()
)
"""The behaviour language's grammar.

An engine test keeps it equal to the types the engine reads."""


@pytest.fixture
def at(tmp_path, monkeypatch):
    return here(tmp_path, monkeypatch)


def unread(faces):
    """Stand in for the parser, reading no line of any item."""
    return [
        {
            "parser_version": "0.1.0",
            "unread": [face["type_line"]],
            "document": {
                "language_version": "0.2.0",
                "item_id": face["item_id"],
                "face": 0,
                "source": "needs_engine_change",
                "status": "written",
                "behaviour": {"name": face["name"], "types": []},
            },
        }
        for face in faces
        if face["face"] == 0
    ]


def documents(made):
    return {
        path.stem: json.loads(path.read_text())
        for path in made.glob("*.json")
        if path.stem != "manifest"
    }


def published(folder, *held):
    """Write a published behaviours release's documents in the release step's layout."""
    (folder / "behaviours").mkdir(parents=True)
    for document in held:
        (folder / "behaviours" / f"{document['item_id']}.json").write_text(
            json.dumps(document)
        )
    return folder


def test_a_behaviours_release_names_its_build_and_the_catalog_release_it_was_made_for(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    made = release.release(
        catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED, parse=unread
    )
    manifest = json.loads((made / "manifest.json").read_text())

    assert manifest["dataset"] == "behaviours"
    assert re.fullmatch(r"\d{8}T\d{6}Z-[0-9a-f]{7,40}", manifest["build_id"])
    assert manifest["created"] == "2026-12-02T13:00:00Z"
    assert manifest["built_from"] == {
        "dataset": "catalog",
        "version": catalog.version,
        "manifest_sha256": hashing.sha256(catalog.path / "manifest.json"),
    }
    held = documents(made)
    assert manifest["items"] == {
        key: document["status"] for key, document in held.items()
    }
    assert manifest["games"] == {"fab": [], "mtg": sorted(held)}


def test_each_golden_magic_item_is_parsed_or_named_as_needing_the_engine(at, tmp_path):
    (catalog,) = at.stage(at.first).staged
    made = release.release(
        catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED
    )
    held = documents(made)
    parsed = json.loads((made / "manifest.json").read_text())["parsed"]
    items = (
        pq.read_table(catalog.path / "items.parquet", columns=["item_id"])
        .column("item_id")
        .to_pylist()
    )

    assert set(held) == set(items)
    assert set(parsed) == set(items) - HAND_WRITTEN
    assert {
        key for key, document in held.items() if document["source"] == "hand-written"
    } == HAND_WRITTEN
    assert held[BOLT]["status"] == "tested"
    assert (
        held[SOL_RING]["source"] == "parsed" and held[SOL_RING]["status"] == "written"
    )
    assert {
        document["source"] for key, document in held.items() if key not in HAND_WRITTEN
    } == {
        "parsed",
        "needs_engine_change",
    }
    for key, document in held.items():
        assert document["face"] == 0 and document["carried"] is False
        assert not list(Draft202012Validator(LANGUAGE).iter_errors(document)), key
        if key in parsed:
            assert parsed[key]["parser_version"]
            assert bool(parsed[key]["unread"]) == (
                document["source"] == "needs_engine_change"
            )


def test_the_release_step_publishes_it_and_its_manifest_meets_the_contract(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    made = release.release(
        catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED
    )
    done = publishing.publish_external(
        made, at.publisher, root=at.root, curated=at.curated
    )
    published = json.loads((at.public / done.path / "manifest.json").read_text())
    manifest = json.loads((made / "manifest.json").read_text())

    validation.check(published, validation.MANIFEST)
    assert published["dataset"] == "behaviours"
    assert published["build_id"] == manifest["build_id"]
    assert published["environment"]["code"]["commit"] == CODE["commit"]
    assert published["built_from"] == [manifest["built_from"]]
    assert all(
        (at.public / done.path / "behaviours" / f"{item}.json").exists()
        for item in manifest["items"]
    )


def test_a_release_built_for_another_catalog_release_is_refused(at, tmp_path):
    (catalog,) = at.stage(at.first).staged
    made = release.release(
        catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED, parse=unread
    )
    manifest = json.loads((made / "manifest.json").read_text())
    manifest["built_from"]["manifest_sha256"] = "0" * 64
    (made / "manifest.json").write_text(json.dumps(manifest))

    with pytest.raises(
        staging.Refused, match="is not the release behaviours was built from"
    ):
        publishing.publish_external(
            made, at.publisher, root=at.root, curated=at.curated
        )


def test_an_item_whose_text_no_longer_reads_carries_its_last_tested_behaviour(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    tested = {
        "language_version": "0.2.0",
        "item_id": SOL_RING,
        "face": 0,
        "source": "parsed",
        "status": "tested",
        "tests": ["sol-ring"],
        "behaviour": {"name": "Sol Ring", "types": ["artifact"]},
    }
    previous = published(tmp_path / "previous", tested)

    made = release.release(
        catalog.path,
        tmp_path / "behaviours",
        ran=RAN,
        created=CREATED,
        parse=unread,
        previous=previous,
    )
    manifest = json.loads((made / "manifest.json").read_text())

    assert documents(made)[SOL_RING] == tested | {"carried": True}
    assert manifest["items"][SOL_RING] == "tested"
    assert manifest["parsed"][SOL_RING] == {
        "parser_version": "0.1.0",
        "unread": ["Artifact"],
    }


def test_a_tested_item_that_drops_is_refused_unless_the_changelog_names_it(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    tested = {
        "language_version": "0.2.0",
        "item_id": "gone",
        "source": "hand-written",
        "status": "tested",
        "behaviour": {"name": "Vanished Relic", "types": ["artifact"]},
    }
    previous = published(tmp_path / "previous", tested)
    changelog = tmp_path / "CHANGELOG.md"
    changelog.write_text(
        "# Changelog\n\n## [Unreleased]\n\n### Removed\n- Nothing yet.\n"
    )
    given = {
        "ran": RAN,
        "created": CREATED,
        "parse": unread,
        "previous": previous,
        "changelog": changelog,
    }

    with pytest.raises(staging.Refused, match="Vanished Relic"):
        release.release(catalog.path, tmp_path / "refused", **given)
    changelog.write_text(
        "# Changelog\n\n## [Unreleased]\n\n### Removed\n- Vanished Relic, whose "
        "behaviour was wrong.\n"
    )
    assert release.release(catalog.path, tmp_path / "behaviours", **given).is_dir()


def test_each_card_of_a_pitch_triplet_is_released_for_the_item_of_its_pitch(
    tmp_path,
):
    catalog = tmp_path / "catalog"
    catalog.mkdir()
    (catalog / "manifest.json").write_text(
        json.dumps({"dataset": "catalog", "version": "0.20261202.0"})
    )
    items = [
        ("strike-1", "Ember Strike", 1),
        ("strike-2", "Ember Strike", 2),
        ("strike-3", "Ember Strike", 3),
        ("recruit", "Brisk Recruit", None),
        ("unwritten", "Unwritten Card", None),
    ]
    pq.write_table(
        pa.Table.from_pylist(
            [{"item_id": key, "game_id": "fab", "name": name} for key, name, _ in items]
        ),
        catalog / "items.parquet",
    )
    pq.write_table(
        pa.Table.from_pylist(
            [
                {
                    "item_id": key,
                    "face": 0,
                    "game_id": "fab",
                    "name": name,
                    "type_line": "Action",
                    "rules_text": "",
                    "cost": None,
                    "extra": json.dumps({"pitch": pitch} if pitch else {"life": 20}),
                }
                for key, name, pitch in items
            ]
        ),
        catalog / "faces.parquet",
    )
    made = release.release(
        catalog, tmp_path / "behaviours", games=("fab",), ran=RAN, created=CREATED
    )

    assert {
        key: document["behaviour"].get("pitch")
        for key, document in documents(made).items()
    } == {
        "strike-1": 1,
        "strike-2": 2,
        "strike-3": 3,
        "recruit": None,
    }
    assert json.loads((made / "manifest.json").read_text())["games"] == {
        "fab": ["recruit", "strike-1", "strike-2", "strike-3"]
    }


def test_a_build_outside_a_container_image_is_refused(monkeypatch):
    monkeypatch.delenv("RIFFLE_IMAGE", raising=False)

    with pytest.raises(staging.Refused, match="outside a container image"):
        release.environment()
