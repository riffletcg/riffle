"""The behaviours release goes through the platform's release step, paired with a real catalog release.

Run from the repository's root: `uv run python -m pytest engine/scripts/test_release.py --no-cov`.
"""

import json
import re
import sys
from datetime import UTC, datetime
from pathlib import Path

import pyarrow as pa
import pyarrow.parquet as pq
import pytest

from riffle.common import hashing
from riffle.releases import publishing, staging, validation
from tests.unit.releases.support import CODE, IMAGE_NAME, PLATFORM, here

sys.path.insert(0, str(Path(__file__).parent))
import release  # noqa: E402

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


@pytest.fixture
def at(tmp_path, monkeypatch):
    return here(tmp_path, monkeypatch)


def test_a_behaviours_release_names_its_build_and_the_catalog_release_it_was_made_for(at, tmp_path):
    (catalog,) = at.stage(at.first).staged
    made = release.release(catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED)
    manifest = json.loads((made / "manifest.json").read_text())

    assert manifest["dataset"] == "behaviours" and manifest["game"] == "mtg"
    assert re.fullmatch(r"\d{8}T\d{6}Z-[0-9a-f]{7,40}", manifest["build_id"])
    assert manifest["created"] == "2026-12-02T13:00:00Z"
    assert manifest["built_from"] == {
        "dataset": "catalog",
        "version": catalog.version,
        "manifest_sha256": hashing.sha256(catalog.path / "manifest.json"),
    }
    documents = [json.loads(path.read_text()) for path in made.glob("*.json") if path.name != "manifest.json"]
    assert "Lightning Bolt" in {document["behaviour"]["name"] for document in documents}
    assert manifest["items"] == {document["item_id"]: document["status"] for document in documents}


def test_the_platform_s_release_step_publishes_it_and_the_manifest_it_writes_meets_the_contract(at, tmp_path):
    (catalog,) = at.stage(at.first).staged
    made = release.release(catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED)
    done = publishing.publish_external(made, at.publisher, root=at.root, curated=at.curated)
    published = json.loads((at.public / done.path / "manifest.json").read_text())

    validation.check(published, validation.MANIFEST)
    assert published["dataset"] == "behaviours"
    assert published["build_id"] == json.loads((made / "manifest.json").read_text())["build_id"]
    assert published["environment"]["code"]["commit"] == CODE["commit"]
    assert published["built_from"] == [json.loads((made / "manifest.json").read_text())["built_from"]]
    items = json.loads((made / "manifest.json").read_text())["items"]
    assert published["coverage"]["behaviours"]["mtg"]["items_tested"] == 1.0
    assert all((at.public / done.path / "behaviours" / f"{item}.json").exists() for item in items)


def test_a_release_built_for_another_catalog_release_is_refused(at, tmp_path):
    (catalog,) = at.stage(at.first).staged
    made = release.release(catalog.path, tmp_path / "behaviours", ran=RAN, created=CREATED)
    manifest = json.loads((made / "manifest.json").read_text())
    manifest["built_from"]["manifest_sha256"] = "0" * 64
    (made / "manifest.json").write_text(json.dumps(manifest))

    with pytest.raises(staging.Refused, match="is not the release behaviours was built from"):
        publishing.publish_external(made, at.publisher, root=at.root, curated=at.curated)


def test_each_card_of_a_flesh_and_blood_pitch_triplet_is_released_for_the_item_of_its_pitch(tmp_path):
    catalog = tmp_path / "catalog"
    catalog.mkdir()
    (catalog / "manifest.json").write_text(json.dumps({"dataset": "catalog", "version": "0.20261202.0"}))
    items = [
        ("strike-1", "Ember Strike", 1),
        ("strike-2", "Ember Strike", 2),
        ("strike-3", "Ember Strike", 3),
        ("recruit", "Brisk Recruit", None),
    ]
    pq.write_table(
        pa.Table.from_pylist([{"item_id": key, "game_id": "fab", "name": name} for key, name, _ in items]),
        catalog / "items.parquet",
    )
    extra = [json.dumps({"pitch": pitch} if pitch else {"life": 20}) for _, _, pitch in items]
    pq.write_table(
        pa.Table.from_pylist(
            [
                {"item_id": key, "face": 0, "extra": said}
                for (key, _, _), said in zip(items, extra, strict=True)
            ]
        ),
        catalog / "faces.parquet",
    )
    made = release.release(catalog, tmp_path / "behaviours", game="fab", ran=RAN, created=CREATED)
    documents = {
        path.stem: json.loads(path.read_text()) for path in made.glob("*.json") if path.stem != "manifest"
    }

    assert {key: document["behaviour"].get("pitch") for key, document in documents.items()} == {
        "strike-1": 1,
        "strike-2": 2,
        "strike-3": 3,
        "recruit": None,
    }
    assert json.loads((made / "manifest.json").read_text())["game"] == "fab"


def test_a_build_outside_a_container_image_is_refused(monkeypatch):
    monkeypatch.delenv("RIFFLE_IMAGE", raising=False)

    with pytest.raises(staging.Refused, match="outside a container image"):
        release.environment()
