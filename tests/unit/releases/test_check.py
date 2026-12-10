"""The release check: what a staged release must hold before it is published."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from riffle.common import hashing
from riffle.releases import checking, publishing
from tests.unit.releases.support import REGISTER

SCRIPT = Path(__file__).resolve().parents[3] / "scripts" / "release-check.py"
PNG = b"\x89PNG\r\n\x1a\n" + bytes(8)


def changed(folder: Path, path: str, data: bytes) -> None:
    """Change one file and stamp the manifest and SHA256SUMS to match.

    This is what a careless hand would do.
    """
    (folder / path).write_bytes(data)
    manifest = json.loads((folder / "manifest.json").read_text())
    for each in manifest["tables"] + manifest["other_files"]:
        if each["path"] == path:
            each |= {"sha256": hashing.sha256(data), "bytes": len(data)}
    if path != "manifest.json":
        (folder / "manifest.json").write_text(json.dumps(manifest))
    listed = sorted(
        each.relative_to(folder).as_posix()
        for each in folder.rglob("*")
        if each.is_file() and each.name != "SHA256SUMS"
    )
    (folder / "SHA256SUMS").write_text(
        "".join(f"{hashing.sha256(folder / each)}  {each}\n" for each in listed)
    )


def test_a_staged_release_passes_before_and_after_it_is_signed(at):
    (staged,) = at.stage(at.first).staged

    assert checking.check(staged.path, root=at.root) == []
    publishing.publish(staged, at.publisher)
    assert checking.check(staged.path, root=at.root) == []


def test_a_file_outside_sha256sums_or_a_picture_is_found(at):
    (staged,) = at.stage(at.first).staged
    (staged.path / "notes.txt").write_text("a stray file")
    (staged.path / "items" / "cover.png").write_bytes(PNG)

    assert checking.check(staged.path, root=at.root) == [
        "items/cover.png is not listed in SHA256SUMS",
        "notes.txt is not listed in SHA256SUMS",
        "items/cover.png is a picture, and a picture is never released",
    ]


def test_a_file_that_does_not_match_its_digest_is_found(at):
    (staged,) = at.stage(at.first).staged
    target = staged.path / "sets.parquet"
    target.write_bytes(target.read_bytes() + b"\0")

    assert checking.check(staged.path, root=at.root) == [
        "sets.parquet does not match its digest"
    ]


def test_a_source_with_no_permission_or_one_its_channel_does_not_carry_is_found(at):
    (staged,) = at.stage(at.first).staged
    manifest = json.loads((staged.path / "manifest.json").read_text())
    manifest["attributions"].append(
        {**manifest["attributions"][0], "source": "elsewhere"}
    )
    changed(staged.path, "manifest.json", json.dumps(manifest).encode())
    unpermitted = checking.check(staged.path, root=at.root)
    manifest["permissions"][0]["permission"] = "show"
    changed(staged.path, "manifest.json", json.dumps(manifest).encode())

    assert unpermitted == ["elsewhere is attributed and has no permission recorded"]
    assert checking.check(staged.path, root=at.root) == [
        "the manifest does not meet its contract: $.permissions[0].permission is not "
        "'release'"
    ]


def test_a_table_that_names_a_person_is_found(at):
    (staged,) = at.stage(at.first).staged
    held = json.loads((staged.path / "schema" / "sets.json").read_text())
    held["fields"].append(
        {"name": "handle", "nullable": True, "type": {"name": "utf8"}, "children": []}
    )
    changed(staged.path, "schema/sets.json", json.dumps(held).encode())

    assert checking.check(staged.path, root=at.root) == ["sets names a person (handle)"]


def test_a_release_over_the_size_budget_is_found(at, monkeypatch):
    (staged,) = at.stage(at.first).staged
    monkeypatch.setattr(checking, "BUDGET", 1000)

    (found,) = checking.check(staged.path, root=at.root)
    assert found.startswith("the release holds ") and found.endswith(
        " bytes, over the budget of 1,000"
    )


def test_a_private_release_may_carry_what_may_only_be_shown(at):
    shown = REGISTER | {"scryfall": REGISTER["scryfall"] | {"redistribute": "no"}}
    private = next(
        each
        for each in at.stage(at.first, register=shown).staged
        if each.channel == "private"
    )

    assert checking.check(private.path, root=at.root) == []


def test_the_script_checks_each_folder_and_exits_three_when_one_fails(at):
    (staged,) = at.stage(at.first).staged
    environment = os.environ | {"RIFFLE_DATA": str(at.root)}

    def run() -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(staged.path)],
            capture_output=True,
            text=True,
            env=environment,
            check=False,
        )

    passed = run()
    (staged.path / "cover.png").write_bytes(PNG)
    failed = run()

    assert (
        passed.returncode == 0
        and passed.stdout == f"{staged.path}: passes the release check\n"
    )
    assert failed.returncode == 3 and "cover.png is a picture" in failed.stdout


@pytest.mark.parametrize("name", ["manifest.json", "SHA256SUMS"])
def test_a_folder_that_is_not_a_whole_release_is_found(at, name):
    (staged,) = at.stage(at.first).staged
    (staged.path / name).unlink()

    assert checking.check(staged.path, root=at.root) == [f"{name} is missing"]
