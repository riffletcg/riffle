import json
import shutil
from datetime import timedelta
from pathlib import Path

import pytest

from riffle.common import hashing
from riffle.releases import channels, publishing, reading, signing, staging
from tests.unit.releases.support import TRUST

ENGINE = Path(__file__).resolve().parents[3] / "engine" / "behaviours" / "mtg"


def opened(at, path: str, **given) -> reading.Release:
    return reading.read(
        at.public / path,
        verifier=at.publisher.verifier,
        trust=TRUST,
        seen=at.root / "seen.json",
        now=at.clock(),
        **given,
    )


def published(at, which: str) -> publishing.Published:
    (staged,) = at.stage(which).staged
    return publishing.publish(staged, at.publisher)


def index(at) -> dict:
    return json.loads((at.public / "index.json").read_text())


def test_a_published_release_is_listed_in_the_signed_index_and_reads_back_verified(at):
    done = published(at, at.first)
    found = opened(at, done.path)

    assert (done.path, done.serial) == ("latest/catalog/0.20261201.0/", 1)
    assert found.index["version"] == "0.20261201.0" and found.layout == "tree"
    assert set(found.signed) == {"manifest.json", "SHA256SUMS"}
    assert index(at)["current"] == {"catalog": {"latest": "0.20261201.0"}}


def test_the_first_public_release_of_magic_s_catalog_is_gated_described_signed_and_read_back(at):
    made = at.stage(at.first)
    done = publishing.publish(made.staged[0], at.publisher)
    found = opened(at, done.path)
    folder = at.public / done.path
    manifest = found.manifest
    sources = {each["source"]: each for each in manifest["attributions"]}

    assert made.refused == {} and [each.channel for each in made.staged] == ["latest"]
    assert manifest["version"].startswith("0.") and "predecessor" not in manifest
    assert "against" not in manifest["diff"] and "The first version" in (folder / "CHANGELOG.md").read_text()
    assert set(sources) == {"scryfall"} and sources["scryfall"]["notices"]
    assert "type: dataset" in (folder / "CITATION.cff").read_text()
    assert (folder / "datasheet.md").exists() and (folder / "provenance.intoto.json").exists()
    assert any(json.loads(path.read_text()) for path in (folder / "items").glob("*.json"))
    assert len(found.files) == len((folder / "SHA256SUMS").read_text().splitlines())


def test_publishing_again_changes_nothing_and_signs_no_new_index(at):
    (staged,) = at.stage(at.first).staged
    first = publishing.publish(staged, at.publisher)
    again = publishing.publish(staged, at.publisher)

    assert again.serial == first.serial == 1


def test_a_changed_byte_in_any_file_fails_verification_naming_the_file(at):
    done = published(at, at.first)
    target = at.public / done.path / "sets.parquet"
    target.write_bytes(target.read_bytes()[:-1] + b"\0")

    with pytest.raises(reading.Failed, match="sets.parquet does not match its digest"):
        opened(at, done.path)


def test_a_signature_by_another_identity_is_refused(at):
    done = published(at, at.first)
    stranger = {
        name: signing.Identity("https://github.com/someone/else/.github/workflows/x.yml@refs/heads/main")
        for name in TRUST
    }

    with pytest.raises(reading.Failed, match="signature does not hold"):
        reading.read(
            at.public / done.path,
            verifier=at.publisher.verifier,
            trust=stranger,
            seen=at.root / "seen.json",
            now=at.clock(),
        )


def test_an_index_older_than_one_seen_or_past_its_expiry_is_refused(at):
    done = published(at, at.first)
    seen = at.root / "seen.json"
    seen.write_text(json.dumps({str(at.public): 5}))

    with pytest.raises(reading.Failed, match="older than serial 5"):
        opened(at, done.path)
    seen.unlink()
    with pytest.raises(reading.Failed, match="stale"):
        reading.read(
            at.public / done.path,
            verifier=at.publisher.verifier,
            trust=TRUST,
            seen=seen,
            now=at.clock() + timedelta(days=8),
        )


def test_a_release_of_a_newer_contract_or_schema_major_is_refused_as_update_required(at):
    done = published(at, at.first)
    copy = at.root / "copy"
    shutil.copytree(at.public / done.path, copy)
    held = json.loads((copy / "manifest.json").read_text())

    with pytest.raises(reading.UpdateRequired) as pinned:
        reading.read(
            copy, verifier=at.publisher.verifier, trust=TRUST, pinned={"sets": 0}, seen=at.root / "seen.json"
        )
    (copy / "manifest.json").write_text(json.dumps(held | {"manifest_version": "3.0.0"}))
    with pytest.raises(reading.UpdateRequired) as newer:
        reading.read(copy, verifier=at.publisher.verifier, trust=TRUST, seen=at.root / "seen.json")

    assert pinned.value.code == newer.value.code == "update_required"


def test_the_latest_channel_keeps_the_newest_seven_versions_and_removes_older_ones_once_their_lock_ends(at):
    for _v in range(9):
        published(at, at.second)
        at.clock.at += timedelta(days=1)
    published(at, at.second)
    listed = [each["version"] for each in index(at)["datasets"]["catalog"]]

    assert listed == [f"0.20261202.{count}" for count in range(3, 10)]
    assert not (at.public / "latest/catalog/0.20261202.0").exists()
    assert (at.public / "latest/catalog/0.20261202.3/manifest.json").exists()
    with pytest.raises(channels.Refused, match="locked"):
        at.publisher.public.delete("latest/catalog/0.20261202.9/manifest.json")


def test_what_may_only_be_shown_is_published_to_the_private_bucket_and_never_listed_publicly(at):
    shown = {"scryfall": {"source": "scryfall", "show": "yes"}}
    made = at.stage(at.first, register=shown)
    private = next(each for each in made.staged if each.channel == "private")
    publishing.publish(private, at.publisher)
    held = json.loads((at.root / "buckets" / "private" / "index.json").read_text())

    assert held["current"] == {"catalog": {"private": "0.20261201.0"}}
    assert not (at.public / "index.json").exists()
    assert (at.root / "buckets" / "private" / "catalog" / "0.20261201.0" / "printings.parquet").exists()


def _engine(at, folder: Path, catalog: dict) -> Path:
    folder.mkdir()
    for name in ("forest.json", "vital-dart.json"):
        shutil.copy(ENGINE / name, folder / name)
    manifest = {
        "dataset": "behaviours",
        "game": "mtg",
        "build_id": "20261202T130000Z-abc1234",
        "created": "2026-12-02T13:00:00Z",
        "environment": json.loads((at.root / "releases/catalog/0.20261201.0/manifest.json").read_text())[
            "environment"
        ],
        "built_from": catalog,
    }
    (folder / "manifest.json").write_text(json.dumps(manifest))
    return folder


def test_the_engine_s_behaviours_are_published_through_the_same_step_paired_with_their_catalog_release(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    digest = hashing.sha256(catalog.path / "manifest.json")
    pair = {"dataset": "catalog", "version": catalog.version, "manifest_sha256": digest}
    done = publishing.publish_external(
        _engine(at, tmp_path / "engine", pair), at.publisher, root=at.root, curated=at.curated
    )
    found = opened(at, done.path)

    assert found.manifest["built_from"] == [pair] and found.index["built_from"] == [pair]
    assert (
        json.loads((at.public / done.path / "behaviours" / "forest.json").read_text())["item_id"] == "forest"
    )
    assert found.manifest["coverage"]["behaviours"]["mtg"]["items_tested"] == 1.0


def test_behaviours_built_from_a_catalog_release_that_is_not_here_or_not_as_named_are_refused(at, tmp_path):
    (catalog,) = at.stage(at.first).staged
    elsewhere = {"dataset": "catalog", "version": "0.20991231.0"}
    altered = {"dataset": "catalog", "version": catalog.version, "manifest_sha256": "0" * 64}

    with pytest.raises(staging.Refused, match="not a release here"):
        publishing.publish_external(
            _engine(at, tmp_path / "one", elsewhere), at.publisher, root=at.root, curated=at.curated
        )
    with pytest.raises(staging.Refused, match="is not the release behaviours was built from"):
        publishing.publish_external(
            _engine(at, tmp_path / "two", altered), at.publisher, root=at.root, curated=at.curated
        )
    with pytest.raises(staging.Refused, match="does not say"):
        publishing.publish_external(ENGINE, at.publisher, root=at.root, curated=at.curated)
