"""riffle release: stage, check, publish, read, withdraw, list, and rehearse.

The engine's release is published too.
"""

import json
import shutil
from pathlib import Path

import pytest

from riffle.config import config_path, tilde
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
    """A data directory with the two days' builds and a register.

    It is set up to publish to local buckets.
    """
    source, first, second = days()
    root = tmp_path / "data"
    shutil.copytree(source, root, symlinks=True)
    for name, row in REGISTER.items():
        lines_ = [f"{key} = {json.dumps(value)}" for key, value in row.items()]
        (root / "private-curation" / "register").mkdir(parents=True, exist_ok=True)
        (root / "private-curation" / "register" / f"{name}.toml").write_text(
            "\n".join(lines_) + "\n"
        )
    monkeypatch.setattr(
        reading, "ROOT", curated(tmp_path / "curation", "catalog", "behaviours")
    )
    with config_path().open("a") as config:
        config.write(
            f'\n[release]\npublic = "{tmp_path / "public"}"\nprivate = '
            f'"{tmp_path / "private"}"\n'
            'zenodo = "stand-in"\nsigner = "stand-in"\n'
        )
    return root, first, second, tmp_path / "public"


def test_stage_publish_and_read_a_release_and_say_each_step(data):
    root, first, _second, public = data

    staged = lines(
        "release", "stage", "catalog", "--build", first, "--data-dir", str(root)
    )
    published = lines(
        "release", "publish", "catalog/0.20261201.0", "--data-dir", str(root)
    )
    verified = lines(
        "release", "read", str(public / "latest/catalog/0.20261201.0"), "--stand-in"
    )

    assert staged == [
        "staged catalog 0.20261201.0 on latest at "
        f"{root / 'releases/catalog/0.20261201.0'}"
    ]
    assert published == [
        "published catalog 0.20261201.0 on latest at latest/catalog/0.20261201.0/; "
        "index serial 1"
    ]
    assert verified[0] == "catalog 0.20261201.0 on latest: verified"
    assert verified[-1] == "listed in the bucket's signed index"


def test_stage_without_a_register_refuses_by_name_and_exits_three(data):
    root, first, _second, _public = data
    shutil.rmtree(root / "private-curation")

    printed = lines(
        "release", "stage", "catalog", "--build", first, "--data-dir", str(root), code=3
    )

    assert (
        printed[0]
        == "there is no register: every table that needs a source's permission is "
        "refused"
    )
    assert "refused printings: scryfall does not let it be released" in printed


def test_read_exits_three_with_the_reason_and_its_code(data, tmp_path):
    root, first, _second, public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    invoke("release", "publish", "catalog/0.20261201.0", "--data-dir", str(root))
    copy = tmp_path / "copy"
    shutil.copytree(public / "latest/catalog/0.20261201.0", copy)
    manifest = json.loads((copy / "manifest.json").read_text())
    (copy / "manifest.json").write_text(
        json.dumps(manifest | {"manifest_version": "3.0.0"})
    )

    found = said("release", "read", str(copy), "--stand-in", code=3)

    assert found["verified"] is False and found["code"] == "update_required"


def test_list_names_each_staged_release_with_its_channel_and_doi(data):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    invoke(
        "release",
        "stage",
        "catalog",
        "--build",
        first,
        "--deposit",
        "--data-dir",
        str(root),
    )

    found = said("release", "list", "--data-dir", str(root))["releases"]

    assert [(each["version"], each["channel"]) for each in found] == [
        ("0.20261201.0", "latest"),
        ("0.20261201.1", "deposit"),
    ]
    assert found[1]["doi"].startswith("10.5072/")


def test_rehearse_runs_the_deposit_steps_failing_after_each_and_writes_a_run_record(
    data,
):
    root, first, _second, _public = data

    found = said(
        "release", "rehearse", "catalog", "--build", first, "--data-dir", str(root)
    )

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


def test_external_publishes_the_engine_s_release_naming_a_catalog_release_that_exists(
    data, tmp_path
):
    root, first, _second, public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    folder = tmp_path / "engine"
    folder.mkdir()
    shutil.copy(ENGINE / "forest.json", folder)
    environment = json.loads(
        (root / "releases/catalog/0.20261201.0/manifest.json").read_text()
    )["environment"]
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

    assert printed == [
        "published behaviours 0.20261202.0 on latest at latest/behaviours/0.20261202.0/"
    ]
    assert (public / "latest/behaviours/0.20261202.0/behaviours/forest.json").exists()
    assert "does not say its dataset" in refused[0]


def test_publishing_with_no_release_settings_says_what_to_add(data):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    text = config_path().read_text()
    config_path().write_text(text[: text.index("[release]")])

    printed = lines(
        "release", "publish", "catalog/0.20261201.0", "--data-dir", str(root), code=3
    )

    assert printed == ["the config's [release] table does not name public or private"]


def test_a_config_file_that_is_not_toml_is_named_in_one_line(data):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    config_path().write_text("[release\n")

    printed = lines(
        "release", "publish", "catalog/0.20261201.0", "--data-dir", str(root), code=3
    )

    assert len(printed) == 1 and printed[0].startswith(
        f"{tilde(config_path())} is not TOML"
    )


def test_publishing_takes_the_zenodo_token_from_env_or_a_credential_or_says_neither(
    data, tmp_path, monkeypatch
):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    text = (
        config_path()
        .read_text()
        .replace('zenodo = "stand-in"', 'zenodo = "https://zenodo.invalid/api"')
    )
    config_path().write_text(text)
    monkeypatch.delenv("RIFFLE_ZENODO_TOKEN", raising=False)
    monkeypatch.delenv("CREDENTIALS_DIRECTORY", raising=False)
    publish = ("release", "publish", "catalog/0.20261201.0", "--data-dir", str(root))

    missing = lines(*publish, code=3)
    (tmp_path / "credentials").mkdir()
    (tmp_path / "credentials" / "zenodo").write_text("a token\n")
    monkeypatch.setenv("CREDENTIALS_DIRECTORY", str(tmp_path / "credentials"))
    held = lines(*publish)
    monkeypatch.setenv("RIFFLE_ZENODO_TOKEN", "another token")
    named = lines(*publish)

    assert missing == [
        "no Zenodo token: set RIFFLE_ZENODO_TOKEN, or give the unit a credential named "
        "zenodo"
    ]
    assert (
        held
        == named
        == [
            "published catalog 0.20261201.0 on latest at latest/catalog/0.20261201.0/; "
            "index serial 1"
        ]
    )


def test_check_says_a_staged_release_passes_or_names_each_problem_and_exits_three(data):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    folder = root / "releases" / "catalog" / "0.20261201.0"

    passed = lines("release", "check", "catalog/0.20261201.0", "--data-dir", str(root))
    (folder / "cover.png").write_bytes(b"\x89PNG\r\n\x1a\n" + bytes(8))
    failed = said(
        "release", "check", "catalog/0.20261201.0", "--data-dir", str(root), code=3
    )

    assert passed == ["catalog 0.20261201.0 passes the release check"]
    assert failed == {
        "passed": False,
        "problems": [
            "cover.png is not listed in SHA256SUMS",
            "cover.png is a picture, and a picture is never released",
        ],
    }


def test_withdraw_marks_a_published_version_in_the_signed_index_and_read_refuses_it(
    data,
):
    root, first, second, public = data
    for build in (first, second):
        invoke("release", "stage", "catalog", "--build", build, "--data-dir", str(root))
    for version in ("0.20261201.0", "0.20261202.0"):
        invoke("release", "publish", f"catalog/{version}", "--data-dir", str(root))

    printed = lines(
        "release",
        "withdraw",
        "catalog/0.20261201.0",
        "--reason",
        "a source asked",
        "--successor",
        "0.20261202.0",
        "--data-dir",
        str(root),
    )
    refused = said(
        "release",
        "read",
        str(public / "latest/catalog/0.20261201.0"),
        "--stand-in",
        code=3,
    )
    unknown = lines(
        "release",
        "withdraw",
        "catalog/0.20991231.0",
        "--reason",
        "x",
        "--data-dir",
        str(root),
        code=1,
    )

    assert printed == ["withdrew catalog 0.20261201.0 on latest; index serial 3"]
    assert (
        refused["reason"]
        == "0.20261201.0 is withdrawn (a source asked); read 0.20261202.0 instead"
    )
    assert unknown == [
        "the index does not list catalog 0.20991231.0, so it cannot be withdrawn"
    ]


def test_each_command_prints_one_json_document_and_says_each_failure_in_plain_text(
    data, tmp_path
):
    root, first, _second, public = data
    staged = said(
        "release",
        "stage",
        "catalog",
        "--build",
        first,
        "--deposit",
        "--data-dir",
        str(root),
    )
    version = staged["staged"][0]["version"]
    published = said(
        "release", "publish", f"catalog/{version}", "--data-dir", str(root)
    )
    verified = said("release", "read", str(public / published["path"]), "--stand-in")
    printed = lines("release", "read", str(public / published["path"]), "--stand-in")
    withdrawn = said(
        "release",
        "withdraw",
        f"catalog/{version}",
        "--reason",
        "a mistake",
        "--data-dir",
        str(root),
    )
    refused = invoke("release", "read", str(public / published["path"]), "--stand-in")
    (root / "releases" / "catalog" / version / "notes.txt").write_text("a stray file")
    checked = lines(
        "release", "check", f"catalog/{version}", "--data-dir", str(root), code=3
    )
    listed = lines("release", "list", "--data-dir", str(root))

    assert staged["refused"] == {} and published["doi"] == verified["manifest"]["doi"]
    assert verified["ref"] is None and "provenance.intoto.json" in verified["signed"]
    assert f"DOI {published['doi']}" in printed
    assert withdrawn == {
        "dataset": "catalog",
        "version": version,
        "channel": "latest",
        "serial": 2,
    }
    assert refused.exit_code == 3 and refused.output.startswith(
        f"failed: {version} is withdrawn (a mistake)"
    )
    assert checked == ["notes.txt is not listed in SHA256SUMS"]
    assert listed == [f"catalog {version} deposit DOI {published['doi']}"]


def test_a_deposit_needs_zenodo_and_a_rehearsal_needs_a_build(data):
    root, first, _second, _public = data
    config_path().write_text(
        config_path().read_text().replace('zenodo = "stand-in"\n', "")
    )

    deposit = lines(
        "release",
        "stage",
        "catalog",
        "--build",
        first,
        "--deposit",
        "--data-dir",
        str(root),
        code=3,
    )
    rehearsal = lines(
        "release", "rehearse", "metagame", "--data-dir", str(root), code=1
    )

    assert deposit == [
        "a deposit needs Zenodo; name it in the config's [release] table"
    ]
    assert rehearsal == ["no build holds metagame"]


def test_rehearse_says_each_run_in_a_line_and_names_its_run_record(data):
    root, first, _second, _public = data

    printed = lines(
        "release", "rehearse", "catalog", "--build", first, "--data-dir", str(root)
    )

    assert printed[0].startswith("failure none: staged ") and printed[0].endswith(
        ": held"
    )
    assert len(printed) == 9 and printed[-1].startswith("run record ")


def test_external_prints_one_json_document(data, tmp_path):
    root, first, _second, _public = data
    invoke("release", "stage", "catalog", "--build", first, "--data-dir", str(root))
    folder = tmp_path / "engine"
    folder.mkdir()
    shutil.copy(ENGINE / "forest.json", folder)
    environment = json.loads(
        (root / "releases/catalog/0.20261201.0/manifest.json").read_text()
    )["environment"]
    manifest = {
        "dataset": "behaviours",
        "build_id": "20261202T130000Z-abc1234",
        "created": "2026-12-02T13:00:00Z",
        "environment": environment,
        "built_from": {"dataset": "catalog", "version": "0.20261201.0"},
    }
    (folder / "manifest.json").write_text(json.dumps(manifest))

    found = said("release", "external", str(folder), "--data-dir", str(root))

    assert (found["dataset"], found["channel"]) == ("behaviours", "latest")


def test_a_bucket_named_as_a_remote_is_reached_through_rclone_and_signed_with_cosign(
    tmp_path,
):
    from riffle.cli import release
    from riffle.releases import channels, signing

    built = release._publisher(
        {"public": "r2:riffle-data", "private": str(tmp_path)}, tmp_path, tmp_path
    )

    assert isinstance(built.public, channels.Rclone) and isinstance(
        built.private, channels.Folder
    )
    assert isinstance(built.signer, signing.Cosign) and built.zenodo is None


def test_the_workflow_signer_stages_in_the_named_bucket_and_checks_with_cosign(
    tmp_path,
):
    from riffle.cli import release
    from riffle.common.errors import RiffleError
    from riffle.releases import channels, signing

    settings = {
        "public": "r2:riffle-data",
        "private": str(tmp_path),
        "signer": "workflow",
    }
    built = release._publisher(
        settings | {"staging": "r2:riffle-staging"}, tmp_path, tmp_path
    )

    assert isinstance(built.signer, signing.Workflow) and isinstance(
        built.verifier, signing.Cosign
    )
    assert built.signer.staging == channels.Rclone("r2:riffle-staging")
    with pytest.raises(RiffleError, match="needs the staging bucket"):
        release._publisher(settings, tmp_path, tmp_path)
