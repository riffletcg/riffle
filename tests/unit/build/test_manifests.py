"""The build manifest's parts: code, engine, place, and the curation a build read."""

import platform
import subprocess
from importlib import metadata

import pytest

from riffle.build import manifests
from riffle.common import files, hashing
from riffle.common.errors import Unreadable


def git(folder, *words: str) -> None:
    identity = [
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "-c",
        "commit.gpgsign=false",
    ]
    subprocess.run(
        ["git", "-C", str(folder), *identity, *words], check=True, capture_output=True
    )


@pytest.fixture
def checkout(tmp_path):
    """A checkout with one commit and a curation folder in it."""
    folder = tmp_path / "checkout"
    (folder / "curation" / "games").mkdir(parents=True)
    (folder / "curation" / "quality.toml").write_text("version = 1\n", encoding="utf-8")
    (folder / "curation" / "games" / "mtg.toml").write_text(
        'code = "mtg"\n', encoding="utf-8"
    )
    git(folder, "init", "--quiet")
    git(folder, "add", ".")
    git(folder, "commit", "--quiet", "-m", "first")
    return folder


def test_the_engine_is_every_version_that_decides_a_files_bytes():
    found = manifests.engine()

    assert set(found) == {"python", "duckdb", "pyarrow", "dbt-core", "dbt-duckdb"}
    assert found["duckdb"] == metadata.version("duckdb")
    assert found["pyarrow"] == metadata.version("pyarrow")


def test_the_environment_names_the_image_the_one_thread_the_platform_and_the_lockfile():
    assert manifests.environment(None)["image"] is None
    assert manifests.environment("")["image"] is None
    found = manifests.environment("registry.example/riffle@sha256:abc")
    assert found["image"] == "registry.example/riffle@sha256:abc"
    assert found["threads"] == 1
    assert found["platform"] == {
        "os": platform.system(),
        "arch": platform.machine(),
        "kernel": platform.release(),
    }
    assert found["lockfile_sha256"] == hashing.sha256(manifests.LOCKFILE)


def test_a_build_from_no_checkout_names_no_lockfile(tmp_path, monkeypatch):
    monkeypatch.setattr(manifests, "LOCKFILE", tmp_path / "uv.lock")

    assert manifests.environment(None)["lockfile_sha256"] is None


def test_the_code_is_the_full_commit_and_the_tag_at_it(checkout, tmp_path):
    full = subprocess.run(
        ["git", "-C", str(checkout), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    assert manifests.code(checkout) | {"version": ""} == {
        "repository": None,
        "commit": full,
        "tag": None,
        "version": "",
    }

    git(checkout, "tag", "v1.2.0")

    assert manifests.code(checkout)["tag"] == "v1.2.0"
    assert manifests.code(checkout)["version"] == metadata.version("riffle")
    assert manifests.code(tmp_path)["commit"] is None


def test_the_commit_is_the_checkouts_and_empty_outside_one(checkout, tmp_path):
    assert len(manifests.commit(checkout)) == 7
    assert manifests.commit(tmp_path) == ""
    assert manifests.commit(tmp_path / "missing") == ""


@pytest.mark.parametrize(
    ("address", "written"),
    [
        (
            "https://github.com/riffletcg/riffle.git",
            "https://github.com/riffletcg/riffle.git",
        ),
        (
            "https://someone:a-key@github.com/riffletcg/riffle.git",
            "https://github.com/riffletcg/riffle.git",
        ),
        (
            "git@github.com:riffletcg/riffle.git",
            "ssh://github.com/riffletcg/riffle.git",
        ),
        ("ssh://git@git.example:2222/riffle.git", "ssh://git.example:2222/riffle.git"),
        ("/srv/git/riffle.git", "/srv/git/riffle.git"),
    ],
)
def test_the_repository_is_written_without_any_name_or_key_in_its_address(
    checkout, address, written
):
    git(checkout, "remote", "add", "origin", address)

    assert manifests.curated(checkout / "curation")["repository"] == written


def test_curation_is_named_by_its_checkouts_commit_and_the_digest_of_its_files(
    checkout,
):
    found = manifests.curated(checkout / "curation")

    assert found["repository"] is None
    assert found["commit"] == manifests.code(checkout)["commit"]
    assert found["commit"].startswith(manifests.commit(checkout))
    assert len(found["sha256"]) == 64
    assert manifests.curated(checkout / "curation") == found


@pytest.mark.parametrize("change", ["edit", "add", "rename"])
def test_any_change_to_a_curation_file_changes_the_digest(checkout, change):
    before = manifests.curated(checkout / "curation")["sha256"]
    quality = checkout / "curation" / "quality.toml"
    if change == "edit":
        quality.write_text("version = 2\n", encoding="utf-8")
    elif change == "add":
        (checkout / "curation" / "games" / "fab.toml").write_text(
            'code = "fab"\n', encoding="utf-8"
        )
    else:
        quality.rename(quality.with_name("gates.toml"))

    assert manifests.curated(checkout / "curation")["sha256"] != before


def test_a_curation_folder_in_no_checkout_has_no_commit(tmp_path):
    (tmp_path / "curation").mkdir()

    found = manifests.curated(tmp_path / "curation")

    assert (found["repository"], found["commit"]) == (None, None)


def test_a_file_that_is_no_manifest_of_this_version_is_said_to_be_unreadable(tmp_path):
    path = tmp_path / "manifest.json"
    files.write_json(path, {"schema_version": manifests.VERSION, "build_id": "a"})
    assert manifests.read(path)["build_id"] == "a"

    for wrong in ({"schema_version": manifests.VERSION + 1}, ["a list"], {}):
        files.write_json(path, wrong)
        with pytest.raises(Unreadable, match="is not a build manifest of version 1"):
            manifests.read(path)
