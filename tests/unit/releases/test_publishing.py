import json
import re
import shutil
from dataclasses import replace
from datetime import timedelta
from pathlib import Path

import pyarrow.parquet as pq
import pytest

from riffle import pictures
from riffle.common import hashing
from riffle.common.errors import RiffleError
from riffle.releases import channels, checking, publishing, reading, signing, staging
from tests.unit.releases.support import TRUST, workflow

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
    assert set(found.signed) == {
        "manifest.json",
        "SHA256SUMS",
        "provenance.intoto.json",
    }
    assert (at.public / done.path / "provenance.intoto.json.sigstore.json").is_file()
    assert index(at)["current"] == {"catalog": {"latest": "0.20261201.0"}}


def test_magic_s_first_public_catalog_release_is_gated_described_signed_and_read_back(
    at,
):
    made = at.stage(at.first)
    done = publishing.publish(made.staged[0], at.publisher)
    found = opened(at, done.path)
    folder = at.public / done.path
    manifest = found.manifest
    sources = {each["source"]: each for each in manifest["attributions"]}

    assert made.refused == {} and [each.channel for each in made.staged] == ["latest"]
    assert manifest["version"].startswith("0.") and "predecessor" not in manifest
    assert (
        "against" not in manifest["diff"]
        and "The first version" in (folder / "CHANGELOG.md").read_text()
    )
    assert set(sources) == {"scryfall"} and sources["scryfall"]["notices"]
    assert "type: dataset" in (folder / "CITATION.cff").read_text()
    assert (folder / "datasheet.md").exists() and (
        folder / "provenance.intoto.json"
    ).exists()
    assert any(
        json.loads(path.read_text()) for path in (folder / "items").glob("*.json")
    )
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

    with pytest.raises(
        reading.Failed, match=r"sets\.parquet does not match its digest"
    ):
        opened(at, done.path)


def test_a_staged_folder_holding_a_picture_is_refused_and_nothing_is_signed_or_uploaded(
    at,
):
    (staged,) = at.stage(at.first).staged
    (staged.path / "cover.png").write_bytes(b"\x89PNG\r\n\x1a\n" + bytes(8))

    with pytest.raises(pictures.Leaked, match=re.escape("cover.png")):
        publishing.publish(staged, at.publisher)
    assert not list(staged.path.glob("*.sigstore.json"))
    assert not at.public.exists()


def test_a_withdrawn_version_stays_listed_and_read_refuses_it_with_reason_and_successor(
    at,
):
    first = published(at, at.first)
    published(at, at.second)

    serial = publishing.withdraw(
        "catalog",
        "0.20261201.0",
        at.publisher,
        reason="a source asked",
        successor="0.20261202.0",
    )
    again = publishing.withdraw(
        "catalog", "0.20261201.0", at.publisher, reason="asked twice"
    )
    entry = index(at)["datasets"]["catalog"][0]

    assert serial == again == 3
    assert (entry["reason"], entry["successor"]) == (
        "a source asked",
        "0.20261202.0",
    ) and entry["withdrawn"]
    assert index(at)["current"] == {"catalog": {"latest": "0.20261202.0"}}
    with pytest.raises(
        reading.Failed,
        match=r"withdrawn \(a source asked\); read 0\.20261202\.0 instead",
    ):
        opened(at, first.path)


def test_withdrawing_names_only_listed_versions_and_says_so_without_a_successor(
    at,
):
    done = published(at, at.first)

    with pytest.raises(
        RiffleError, match=re.escape("does not list catalog 0.20991231.0")
    ):
        publishing.withdraw(
            "catalog", "0.20991231.0", at.publisher, reason="no such version"
        )
    with pytest.raises(
        RiffleError, match=re.escape("0.20991231.0, which it does not list")
    ):
        publishing.withdraw(
            "catalog",
            done.version,
            at.publisher,
            reason="wrong",
            successor="0.20991231.0",
        )
    publishing.withdraw("catalog", done.version, at.publisher, reason="taken down")
    with pytest.raises(reading.Failed, match=r"is withdrawn \(taken down\)$"):
        opened(at, done.path)


def test_a_signature_by_another_identity_is_refused(at):
    done = published(at, at.first)
    stranger = {
        name: signing.Identity(
            "https://github.com/someone/else/.github/workflows/release.yml"
        )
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


def test_a_release_of_a_newer_contract_or_schema_major_is_refused_as_update_required(
    at,
):
    done = published(at, at.first)
    copy = at.root / "copy"
    shutil.copytree(at.public / done.path, copy)
    held = json.loads((copy / "manifest.json").read_text())

    with pytest.raises(reading.UpdateRequired) as pinned:
        reading.read(
            copy,
            verifier=at.publisher.verifier,
            trust=TRUST,
            pinned={"sets": 0},
            seen=at.root / "seen.json",
        )
    (copy / "manifest.json").write_text(
        json.dumps(held | {"manifest_version": "3.0.0"})
    )
    with pytest.raises(reading.UpdateRequired) as newer:
        reading.read(
            copy,
            verifier=at.publisher.verifier,
            trust=TRUST,
            seen=at.root / "seen.json",
        )

    assert pinned.value.code == newer.value.code == "update_required"


def test_the_latest_channel_keeps_the_newest_seven_and_drops_older_ones_once_unlocked(
    at,
):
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


def test_what_may_only_be_shown_is_published_privately_and_never_listed_publicly(
    at,
):
    shown = {"scryfall": {"source": "scryfall", "show": "yes"}}
    made = at.stage(at.first, register=shown)
    private = next(each for each in made.staged if each.channel == "private")
    publishing.publish(private, at.publisher)
    held = json.loads((at.root / "buckets" / "private" / "index.json").read_text())

    assert held["current"] == {"catalog": {"private": "0.20261201.0"}}
    assert not (at.public / "index.json").exists()
    assert (
        at.root
        / "buckets"
        / "private"
        / "catalog"
        / "0.20261201.0"
        / "printings.parquet"
    ).exists()


def _engine(at, folder: Path, catalog: dict) -> Path:
    folder.mkdir()
    for name in ("forest.json", "vital-dart.json"):
        shutil.copy(ENGINE / name, folder / name)
    manifest = {
        "dataset": "behaviours",
        "game": "mtg",
        "build_id": "20261202T130000Z-abc1234",
        "created": "2026-12-02T13:00:00Z",
        "environment": json.loads(
            (at.root / "releases/catalog/0.20261201.0/manifest.json").read_text()
        )["environment"],
        "built_from": catalog,
    }
    (folder / "manifest.json").write_text(json.dumps(manifest))
    return folder


def test_engine_behaviours_go_through_the_same_step_paired_with_their_catalog_release(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    digest = hashing.sha256(catalog.path / "manifest.json")
    pair = {"dataset": "catalog", "version": catalog.version, "manifest_sha256": digest}
    done = publishing.publish_external(
        _engine(at, tmp_path / "engine", pair),
        at.publisher,
        root=at.root,
        curated=at.curated,
    )
    found = opened(at, done.path)

    assert found.manifest["built_from"] == [pair] and found.index["built_from"] == [
        pair
    ]
    assert (
        json.loads((at.public / done.path / "behaviours" / "forest.json").read_text())[
            "item_id"
        ]
        == "forest"
    )
    assert found.manifest["coverage"]["behaviours"]["mtg"]["items_tested"] == 1.0


def test_two_games_keep_coverage_per_game_and_name_what_the_parser_left_unread(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    folder = _engine(
        at, tmp_path / "engine", {"dataset": "catalog", "version": catalog.version}
    )
    strike = {
        "item_id": "strike",
        "source": "needs_engine_change",
        "status": "written",
        "face": 0,
        "carried": True,
    }
    (folder / "strike.json").write_text(json.dumps(strike))
    manifest = json.loads((folder / "manifest.json").read_text())
    del manifest["game"]
    manifest |= {
        "games": {"mtg": ["forest", "vital-dart"], "fab": ["strike"]},
        "parsed": {"strike": {"parser_version": "0.3.0", "unread": ["Go again"]}},
    }
    (folder / "manifest.json").write_text(json.dumps(manifest))

    staged = staging.external(folder, root=at.root, curated=at.curated)
    held = json.loads((staged.path / "manifest.json").read_text())
    rows = {
        row["item_id"]: row
        for row in pq.read_table(staged.path / held["tables"][0]["path"]).to_pylist()
    }

    assert held["coverage"]["behaviours"] == {
        "mtg": {"items_parsed": 1.0, "items_executes": 1.0, "items_tested": 1.0},
        "fab": {"items_parsed": 0.0, "items_executes": 0.0, "items_tested": 0.0},
    }
    assert {
        key: rows["strike"][key]
        for key in ("face", "carried", "parser_version", "unread")
    } == {
        "face": 0,
        "carried": True,
        "parser_version": "0.3.0",
        "unread": ["Go again"],
    }
    assert {
        key: rows["forest"][key]
        for key in ("face", "carried", "parser_version", "unread")
    } == {
        "face": 0,
        "carried": False,
        "parser_version": None,
        "unread": [],
    }


def test_behaviours_from_a_catalog_release_absent_or_not_as_named_are_refused(
    at, tmp_path
):
    (catalog,) = at.stage(at.first).staged
    elsewhere = {"dataset": "catalog", "version": "0.20991231.0"}
    altered = {
        "dataset": "catalog",
        "version": catalog.version,
        "manifest_sha256": "0" * 64,
    }

    with pytest.raises(staging.Refused, match="not a release here"):
        publishing.publish_external(
            _engine(at, tmp_path / "one", elsewhere),
            at.publisher,
            root=at.root,
            curated=at.curated,
        )
    with pytest.raises(
        staging.Refused, match="is not the release behaviours was built from"
    ):
        publishing.publish_external(
            _engine(at, tmp_path / "two", altered),
            at.publisher,
            root=at.root,
            curated=at.curated,
        )
    with pytest.raises(staging.Refused, match="does not say"):
        publishing.publish_external(
            ENGINE, at.publisher, root=at.root, curated=at.curated
        )


def test_a_stray_file_or_a_damaged_bundle_is_found_before_anything_is_signed_again(at):
    (staged,) = at.stage(at.first).staged
    (staged.path / "manifest.json.sigstore.json").write_text("not a bundle")
    publishing.publish(staged, at.publisher)
    (other,) = at.stage(at.second).staged
    (other.path / "notes.txt").write_text("a stray file")

    with pytest.raises(
        checking.Unready, match=re.escape("notes.txt is not listed in SHA256SUMS")
    ):
        publishing.publish(other, at.publisher)
    assert at.publisher.verifier.verify(
        (staged.path / "manifest.json").read_bytes(),
        (staged.path / "manifest.json.sigstore.json").read_bytes(),
        TRUST["latest"],
    )


def test_a_bucket_whose_index_has_no_signature_is_not_listed_in(at):
    published(at, at.first)
    (at.public / "index.json.sigstore.json").unlink()
    (staged,) = at.stage(at.second).staged

    with pytest.raises(signing.Unsigned, match="no signature beside it"):
        publishing.publish(staged, at.publisher)


def test_no_zenodo_abandons_a_deposit_and_a_folder_with_no_manifest_is_not_a_release(
    at, tmp_path
):
    (staged,) = at.stage(at.first, deposit=at.publisher.zenodo).staged

    with pytest.raises(publishing.Abandoned, match="needs Zenodo"):
        publishing.publish(staged, replace(at.publisher, zenodo=None))
    with pytest.raises(RiffleError, match="is not a staged release"):
        publishing.publish(tmp_path, at.publisher)


def returned(staged: staging.Staged, signer: signing.StandIn) -> None:
    """Take the release workflow's signatures back into a staged release.

    This is what downloading the workflow's artifact does.
    """
    held = json.loads((staged.path / staging.NAME).read_text())
    for name, bundle in held["signatures"].items():
        made = signer.attest if name == held["provenance"]["statement"] else signer.sign
        (staged.path / bundle).write_bytes(made(staged.path / name))


def test_build_machine_uses_only_the_workflow_s_signatures_and_has_it_sign_the_index(
    at, tmp_path
):
    signer, held, _paused = workflow(tmp_path)
    publisher = replace(at.publisher, signer=signer)
    (staged,) = at.stage(at.first).staged

    with pytest.raises(signing.Unreturned, match="download its artifact signed into"):
        publishing.publish(staged, publisher)
    assert (
        not (at.public / "index.json").exists() and not (at.public / "latest").exists()
    )
    returned(staged, at.publisher.signer)
    done = publishing.publish(staged, publisher)

    assert opened(at, done.path).index["version"] == "0.20261201.0"
    staged_index = (
        tmp_path
        / "staging"
        / "indexes"
        / f"{hashing.sha256(at.public / 'index.json')}.json"
    )
    assert staged_index.read_bytes() == (at.public / "index.json").read_bytes()
    assert (
        sum(
            call.startswith("workflow run release.yml")
            for call in json.loads(held.read_text())["calls"]
        )
        == 1
    )


def test_a_deposit_awaiting_signatures_keeps_its_draft_and_publishes_once_they_are_back(
    at, tmp_path
):
    signer, _held, _paused = workflow(tmp_path)
    publisher = replace(at.publisher, signer=signer)
    (staged,) = at.stage(at.first, deposit=at.publisher.zenodo).staged

    with pytest.raises(signing.Unreturned):
        publishing.publish(staged, publisher)
    assert staged.path.is_dir() and publishing.sidecar(staged).is_file()
    returned(staged, at.publisher.signer)

    assert publishing.publish(staged, publisher).doi
