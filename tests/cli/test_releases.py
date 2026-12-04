"""riffle release: stage, publish, read, list, rehearse, and publish the engine's release."""

import json
import shutil
from pathlib import Path

import pytest

from riffle.config import config_path
from riffle.curation import reading
from tests.cli.conftest import lines
from tests.conftest import invoke
from tests.unit.releases.support import REGISTER, curated, days

ENGINE = Path(__file__).resolve().parents[2] / "engine" / "behaviours" / "mtg"


def said(*args: str, code: int = 0):
    result = invoke(*args, "--json")
    assert result.exit_code == code, result.output
    return json.loads(result.output)


@pytest.fixture
def data(tmp_path, monkeypatch):
    """A data directory with the two days' builds and a register, set up to publish to local buckets."""
    source, first, second = days()
    root = tmp_path / "data"
    shutil.copytree(source, root, symlinks=True)
    for name, row in REGISTER.items():
        lines_ = [f"{key} = {json.dumps(value)}" for key, value in row.items()]
        (root / "private-curation" / "register").mkdir(parents=True, exist_ok=True)
        (root / "private-curation" / "register" / f"{name}.toml").write_text("\n".join(lines_) + "\n")
    monkeypatch.setattr(reading, "ROOT", curated(tmp_path / "curation", "catalog", "behaviours"))
    with config_path().open("a") as config:
        config.write(
            f'\n[release]\npublic = "{tmp_path / "public"}"\nprivate = "{tmp_path / "private"}"\n'
            'zenodo = "stand-in"\nsigner = "stand-in"\n'
        )
    return root, first, second, tmp_path / "public"


def test_stage_publish_and_read_a_release_and_say_each_step(data):
    root, first, _second, public = data

    staged = lines("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    published = lines("release", "publish", "catalog/0.20261201.0", "--data-dir", str(root))
    verified = lines("release", "read", str(public / "latest/catalog/0.20261201.0"), "--stand-in")

    assert staged == [f"staged catalog 0.20261201.0 on latest at {root / 'releases/catalog/0.20261201.0'}"]
    assert published == [
        "published catalog 0.20261201.0 on latest at latest/catalog/0.20261201.0/; index serial 1"
    ]
    assert verified[0] == "catalog 0.20261201.0 on latest: verified"
    assert verified[-1] == "listed in the bucket's signed index"


def test_stage_without_a_register_refuses_by_name_and_exits_three(data):
    root, first, _second, _public = data
    shutil.rmtree(root / "private-curation")

    printed = lines("release", "stage", "catalog", "--build", first, "--data-dir", str(root), code=3)

    assert printed[0] == "there is no register: every table that needs a source's permission is refused"
    assert "refused printings: scryfall does not let it be released" in printed


def test_read_exits_three_with_the_reason_and_its_code(data, tmp_path):
    root, first, _second, public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    invoke("release", "publish", "catalog/0.20261201.0", "--data-dir", str(root))
    copy = tmp_path / "copy"
    shutil.copytree(public / "latest/catalog/0.20261201.0", copy)
    manifest = json.loads((copy / "manifest.json").read_text())
    (copy / "manifest.json").write_text(json.dumps(manifest | {"manifest_version": "3.0.0"}))

    found = said("release", "read", str(copy), "--stand-in", code=3)

    assert found["verified"] is False and found["code"] == "update_required"


def test_list_names_each_staged_release_with_its_channel_and_doi(data):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    invoke("release", "stage", "catalog", "--build", first, "--deposit", "--data-dir", str(root))

    found = said("release", "list", "--data-dir", str(root))["releases"]

    assert [(each["version"], each["channel"]) for each in found] == [
        ("0.20261201.0", "latest"),
        ("0.20261201.1", "deposit"),
    ]
    assert found[1]["doi"].startswith("10.5072/")


def test_rehearse_runs_the_deposit_sequence_with_a_failure_after_each_step_and_writes_a_run_record(data):
    root, first, _second, _public = data

    found = said("release", "rehearse", "catalog", "--build", first, "--data-dir", str(root))

    assert found["passed"] is True
    assert [run["fail_after"] for run in found["runs"]] == [
        None,
        "stage",
        "verify",
        "sign",
        "deposit",
        "record",
        "upload",
        "index",
    ]
    assert (root / "runs" / found["run"] / "ro-crate-metadata.json").exists()
    assert not (root / "releases" / "catalog").exists()


def test_external_publishes_the_engine_s_release_once_it_names_a_catalog_release_that_exists(data, tmp_path):
    root, first, _second, public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    folder = tmp_path / "engine"
    folder.mkdir()
    shutil.copy(ENGINE / "forest.json", folder)
    environment = json.loads((root / "releases/catalog/0.20261201.0/manifest.json").read_text())[
        "environment"
    ]
    (folder / "manifest.json").write_text(
        json.dumps(
            {
                "dataset": "behaviours",
                "build_id": "20261202T130000Z-abc1234",
                "created": "2026-12-02T13:00:00Z",
                "environment": environment,
                "built_from": {"dataset": "catalog", "version": "0.20261201.0"},
            }
        )
    )

    printed = lines("release", "external", str(folder), "--data-dir", str(root))
    refused = lines("release", "external", str(ENGINE), "--data-dir", str(root), code=1)

    assert printed == ["published behaviours 0.20261202.0 on latest at latest/behaviours/0.20261202.0/"]
    assert (public / "latest/behaviours/0.20261202.0/behaviours/forest.json").exists()
    assert "does not say its dataset" in refused[0]


def test_publishing_with_no_release_settings_says_what_to_add(data):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    text = config_path().read_text()
    config_path().write_text(text[: text.index("[release]")])

    result = invoke("release", "publish", "catalog/0.20261201.0", "--data-dir", str(root))

    assert result.exit_code == 2 and "does not name public or private" in result.output
