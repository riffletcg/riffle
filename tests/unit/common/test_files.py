import json
import os
from datetime import UTC, datetime

import pytest

from riffle.common import files, times
from riffle.common.errors import Unreadable


def test_the_data_directory_is_the_override_then_the_variable_then_the_xdg_home(
    tmp_path, monkeypatch
):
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


def test_a_write_killed_before_its_rename_leaves_the_old_file_and_no_part(
    tmp_path, monkeypatch
):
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
    monkeypatch.setattr(
        os, "fsync", lambda fd: (synced.append(os.fstat(fd).st_mode), real(fd))
    )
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
    with pytest.raises(Unreadable, match=r"owed\.json: is not JSON"):
        files.read_json(path, default={})
    assert path.read_text() == '{"x":'
    assert json.loads('{"x": 1}') == {"x": 1}


def test_a_file_written_by_something_else_takes_its_place_whole(tmp_path):
    path = tmp_path / "parsed" / "rows.parquet"
    with files.replacing(path) as part:
        part.write_bytes(b"rows")
        assert not path.exists()
    assert path.read_bytes() == b"rows"
    assert [p.name for p in path.parent.iterdir()] == ["rows.parquet"]


def test_a_block_that_raises_leaves_the_old_file_and_no_temporary_one(tmp_path):
    path = tmp_path / "rows.parquet"
    path.write_bytes(b"old")
    with pytest.raises(RuntimeError), files.replacing(path) as part:  # noqa: PT012
        part.write_bytes(b"half")
        raise RuntimeError("the export failed")
    assert path.read_bytes() == b"old"
    assert [p.name for p in tmp_path.iterdir()] == ["rows.parquet"]


def test_text_and_lines_read_as_none_when_there_is_no_file(tmp_path):
    path = tmp_path / "log.jsonl"
    assert files.read_text(path) is None
    assert files.read_lines(path) == []
    path.write_text("a\nb\n")
    assert files.read_lines(path) == ["a", "b"]


def test_a_file_that_is_not_text_is_an_error_by_name(tmp_path):
    path = tmp_path / "log.jsonl"
    path.write_bytes(b"\xff\xfe")
    with pytest.raises(Unreadable, match=r"log\.jsonl: cannot be read"):
        files.read_lines(path)


def test_toml_reads_as_its_table_and_none_when_there_is_no_file(tmp_path):
    path = tmp_path / "jobs.toml"
    assert files.read_toml(path) is None
    path.write_text('version = 1\nname = "parse"\n')
    assert files.read_toml(path) == {"version": 1, "name": "parse"}


def test_a_damaged_toml_file_is_an_error_and_is_left_as_it_is(tmp_path):
    path = tmp_path / "jobs.toml"
    path.write_text("version = \n")
    with pytest.raises(Unreadable, match=r"jobs\.toml: is not TOML"):
        files.read_toml(path)
    assert path.read_text() == "version = \n"


def test_a_file_set_aside_is_named_by_the_one_clock_and_never_overwrites_an_earlier_one(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(
        times, "now", lambda: datetime(2026, 9, 21, 12, 0, 0, 500, tzinfo=UTC)
    )
    path = tmp_path / "state.json"
    for text in ("first", "second", "third"):
        path.write_text(text)
        aside = files.set_aside(path)
        assert not path.exists() and aside.read_text() == text
    named = "state.json.damaged-20260921T120000Z"
    assert sorted(p.name for p in tmp_path.iterdir()) == [
        named,
        f"{named}-1",
        f"{named}-2",
    ]
