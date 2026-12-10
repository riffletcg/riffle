"""Read caches, replace files durably and whole, and lock between runs."""

import os
import stat
from pathlib import Path

import pytest

from riffle import files, locks
from riffle.export import obsidian


@pytest.mark.parametrize(
    ("content", "expected"),
    [
        (None, {}),
        (b"", {}),
        (b'{"cut":', {}),
        (b"\xff", {}),
        (b"[]", {}),
        (b"null", {}),
        (b"false", {}),
        (
            '{"name": "é", "nested": {"count": 2}}'.encode(),
            {"name": "é", "nested": {"count": 2}},
        ),
    ],
    ids=[
        "missing",
        "empty",
        "truncated",
        "invalid UTF-8",
        "array",
        "null",
        "boolean",
        "object",
    ],
)
def test_read_json_object_returns_only_readable_objects(tmp_path, content, expected):
    path = tmp_path / "cache.json"
    if content is not None:
        path.write_bytes(content)
    assert files.read_json_object(path) == expected


def test_a_cache_that_cannot_be_opened_returns_a_fresh_empty_object(
    tmp_path, monkeypatch
):
    def unreadable(path, **kwargs):
        raise PermissionError("not readable")

    monkeypatch.setattr(Path, "read_text", unreadable)
    first = files.read_json_object(tmp_path / "first.json")
    first["changed"] = True
    assert files.read_json_object(tmp_path / "second.json") == {}


@pytest.mark.parametrize("before", [None, b"old"])
def test_replacement_becomes_visible_only_after_the_block_finishes(tmp_path, before):
    path = tmp_path / "nested" / "cache.json"
    if before is not None:
        path.parent.mkdir()
        path.write_bytes(before)
    with files.replacing(path) as part:
        assert part == path.with_name(f".cache.json.{os.getpid()}.part")
        part.write_bytes(b"new")
        assert (path.read_bytes() if path.exists() else None) == before
    assert path.read_bytes() == b"new"
    assert not part.exists()


def test_a_replacement_syncs_the_file_and_then_its_folder(tmp_path, monkeypatch):
    synced = []
    monkeypatch.setattr(
        "os.fsync", lambda fd: synced.append(stat.S_ISDIR(os.fstat(fd).st_mode))
    )
    with files.replacing(tmp_path / "state.json") as part:
        part.write_text("{}")
    assert synced == [False, True]


def _refused(part, destination):
    raise OSError("rename refused")


def _unsynced(fd):
    raise OSError("sync failed")


@pytest.mark.parametrize(
    ("error", "patch"),
    [
        (ValueError, None),
        (KeyboardInterrupt, None),
        (OSError, ("pathlib.Path.replace", _refused)),
        (OSError, ("os.fsync", _unsynced)),
    ],
    ids=["failure", "interrupted", "rename refused", "sync failed"],
)
def test_a_write_stopped_before_its_rename_leaves_the_old_file_and_no_part(
    tmp_path, monkeypatch, error, patch
):
    path = tmp_path / "state.json"
    path.write_bytes(b"old")
    if patch is not None:
        monkeypatch.setattr(*patch)
    with pytest.raises(error), files.replacing(path) as part:  # noqa: PT012
        part.write_bytes(b"partial")
        if patch is None:
            raise error("stopped")
    assert path.read_bytes() == b"old"
    assert [p.name for p in tmp_path.iterdir()] == ["state.json"]


def test_a_lock_names_its_holder_and_a_run_that_finds_it_held_leaves_it_so(tmp_path):
    path = tmp_path / "jobs" / "trickle.lock"
    with locks.held(path) as first:
        with locks.held(path) as second:
            assert (first, second) == (True, False)
        assert path.read_text() == f"{os.getpid()}\n"


def test_notes_keep_the_hidden_temporary_name_and_skip_unchanged_content(
    tmp_path, monkeypatch
):
    path = tmp_path / "note.md"
    replaced = []
    replace = Path.replace

    def record(part, destination):
        replaced.append(part.name)
        return replace(part, destination)

    monkeypatch.setattr(Path, "replace", record)
    assert obsidian.write_whole(path, "é\n")
    changed_at = path.stat().st_mtime_ns
    assert not obsidian.write_whole(path, "é\n")
    assert replaced == [f".note.md.{os.getpid()}.part"]
    assert path.stat().st_mtime_ns == changed_at
    assert path.read_bytes() == "é\n".encode()
