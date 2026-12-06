import json
import os

import pytest

from riffle.common import files
from riffle.common.errors import Unreadable


def test_the_data_directory_is_the_override_then_the_variable_then_the_xdg_home(tmp_path, monkeypatch):
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "xdg"))
    monkeypatch.delenv(files.DATA_ENV, raising=False)
    assert files.data_dir() == tmp_path / "xdg" / "riffle"
    monkeypatch.setenv(files.DATA_ENV, str(tmp_path / "named"))
    assert files.data_dir() == tmp_path / "named"
    assert files.data_dir(tmp_path / "flag") == tmp_path / "flag"


def test_each_directory_of_the_layout_is_under_the_data_directory(tmp_path):
    layout = files.layout(tmp_path)
    assert layout.state("scryfall") == tmp_path / "state" / "scryfall"
    assert layout.captures_private == tmp_path / "captures-private"
    assert layout.runs == tmp_path / "runs"
    assert layout.private_curation == tmp_path / "private-curation"


def test_a_write_lands_whole_and_leaves_no_temporary_file(tmp_path):
    path = tmp_path / "deep" / "state.json"
    files.atomic_write(path, "first")
    files.atomic_write(path, b"second")
    assert path.read_bytes() == b"second"
    assert [p.name for p in path.parent.iterdir()] == ["state.json"]


def test_a_write_killed_before_its_rename_leaves_the_old_file_and_no_part(tmp_path, monkeypatch):
    path = tmp_path / "state.json"
    files.atomic_write(path, "old")

    def killed(fd):
        raise KeyboardInterrupt

    monkeypatch.setattr(os, "fsync", killed)
    with pytest.raises(KeyboardInterrupt):
        files.atomic_write(path, "new, and cut off")
    assert path.read_text() == "old"
    assert [p.name for p in tmp_path.iterdir()] == ["state.json"]


def test_a_write_syncs_the_file_and_then_its_directory(tmp_path, monkeypatch):
    synced = []
    real = os.fsync
    monkeypatch.setattr(os, "fsync", lambda fd: (synced.append(os.fstat(fd).st_mode), real(fd)))
    files.atomic_write(tmp_path / "a", "x")
    import stat

    assert [stat.S_ISDIR(mode) for mode in synced] == [False, True]


def test_an_appended_line_is_one_line_and_is_synced(tmp_path, monkeypatch):
    synced = []
    real = os.fsync
    monkeypatch.setattr(os, "fsync", lambda fd: (synced.append(fd), real(fd)))
    log = tmp_path / "log" / "2026-11.jsonl"
    files.append_line(log, '{"a": 1}')
    files.append_line(log, '{"a": 2}')
    assert log.read_text() == '{"a": 1}\n{"a": 2}\n'
    assert len(synced) == 3
    with pytest.raises(ValueError, match="line break"):
        files.append_line(log, "two\nlines")


def test_json_written_reads_back_and_equal_values_give_equal_files(tmp_path):
    files.write_json(tmp_path / "a.json", {"b": 1, "a": [2]})
    files.write_json(tmp_path / "b.json", {"a": [2], "b": 1})
    assert files.read_json(tmp_path / "a.json") == {"a": [2], "b": 1}
    assert (tmp_path / "a.json").read_bytes() == (tmp_path / "b.json").read_bytes()


def test_a_missing_json_file_reads_as_the_default(tmp_path):
    assert files.read_json(tmp_path / "none.json", default={}) == {}


def test_a_damaged_json_file_is_an_error_and_is_left_as_it_is(tmp_path):
    path = tmp_path / "owed.json"
    path.write_text('{"x":')
    with pytest.raises(Unreadable, match="owed.json: is not JSON"):
        files.read_json(path, default={})
    assert path.read_text() == '{"x":'
    assert json.loads('{"x": 1}') == {"x": 1}
