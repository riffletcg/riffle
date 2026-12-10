from datetime import date

import pytest

from riffle.common.errors import Unreadable
from riffle.curation.reading import VERSION, Either, Keyed, Table, each, folder, read

SHAPE = Table(
    required={"version": VERSION, "name": str, "sizes": [int]},
    optional={
        "kind": ("deck", "cube"),
        "on": date,
        "share": float,
        "rows": Keyed(Table(required={"n": int})),
    },
)


def written(tmp_path, text, name="thing.toml"):
    path = tmp_path / name
    path.write_text(text, encoding="utf-8")
    return path


def refusal(tmp_path, text, shape=SHAPE):
    with pytest.raises(Unreadable) as refused:
        read(written(tmp_path, text), shape)
    assert str(refused.value).startswith(f"{tmp_path / 'thing.toml'}: ")
    return refused.value.why


def test_a_file_of_its_shape_is_returned_as_its_table(tmp_path):
    path = written(
        tmp_path,
        'version = 1\nname = "a"\nsizes = [60, 15]\non = 2026-11-01\nshare = 1\n',
    )
    assert read(path, SHAPE) == {
        "version": 1,
        "name": "a",
        "sizes": [60, 15],
        "on": date(2026, 11, 1),
        "share": 1,
    }


def test_a_missing_file_is_refused_by_name_unless_it_is_not_required(tmp_path):
    with pytest.raises(Unreadable, match=r"thing\.toml: is missing"):
        read(tmp_path / "thing.toml", SHAPE)
    assert read(tmp_path / "thing.toml", SHAPE, required=False) == {}


def test_a_file_that_is_not_toml_is_refused_by_name(tmp_path):
    assert refusal(tmp_path, "version = 1\nname = \n").startswith("is not TOML")
    (tmp_path / "thing.toml").write_bytes(b"\xff\xfe")
    with pytest.raises(Unreadable, match="cannot be read"):
        read(tmp_path / "thing.toml", SHAPE)


def test_a_file_that_cannot_be_opened_is_refused_by_name(tmp_path):
    (tmp_path / "thing.toml").mkdir()
    with pytest.raises(Unreadable, match=r"thing\.toml: cannot be read"):
        read(tmp_path / "thing.toml", SHAPE)


def test_a_file_with_no_version_or_one_this_code_does_not_read_is_refused(tmp_path):
    assert refusal(tmp_path, 'name = "a"\nsizes = []\n') == "version is missing"
    assert (
        refusal(tmp_path, 'version = 2\nname = "a"\nsizes = []\n')
        == "version is 2, not 1"
    )
    assert (
        refusal(tmp_path, 'version = true\nname = "a"\nsizes = []\n')
        == "version is True, not 1"
    )


def test_a_missing_key_is_refused_by_name(tmp_path):
    assert refusal(tmp_path, 'version = 1\nname = "a"\n') == "sizes is missing"


def test_a_key_the_shape_does_not_name_is_refused(tmp_path):
    why = refusal(tmp_path, 'version = 1\nname = "a"\nsizes = []\nsize = 60\n')
    assert why == "size is not a key this file may have"


def test_a_value_of_the_wrong_kind_is_refused_with_where_it_is(tmp_path):
    head = 'version = 1\nname = "a"\n'
    assert (
        refusal(tmp_path, "version = 1\nname = 7\nsizes = []\n")
        == "name should be text, and is 7"
    )
    assert (
        refusal(tmp_path, head + 'sizes = [60, "x"]\n')
        == "sizes[1] should be a whole number, and is 'x'"
    )
    assert (
        refusal(tmp_path, head + "sizes = [true]\n")
        == "sizes[0] should be a whole number, and is True"
    )
    assert (
        refusal(tmp_path, head + "sizes = 60\n") == "sizes should be a list, and is 60"
    )
    assert (
        refusal(tmp_path, head + 'sizes = []\nkind = "army"\n')
        == "kind is 'army', not 'deck' or 'cube'"
    )
    assert (
        refusal(tmp_path, head + 'sizes = []\nshare = "half"\n')
        == "share should be a number, and is 'half'"
    )
    assert refusal(tmp_path, head + "sizes = []\n[rows.first]\nn = 1.5\n") == (
        "rows.first.n should be a whole number, and is 1.5"
    )


def test_a_time_is_not_a_date(tmp_path):
    why = refusal(
        tmp_path, 'version = 1\nname = "a"\nsizes = []\non = 2026-11-01T00:00:00Z\n'
    )
    assert why.startswith("on should be a date")


def test_an_open_table_keeps_the_keys_its_shape_does_not_name(tmp_path):
    path = written(tmp_path, 'version = 1\nanything = "kept"\n')
    assert (
        read(path, Table(required={"version": VERSION}, open=True))["anything"]
        == "kept"
    )


def test_a_value_may_be_of_either_of_two_kinds_and_of_no_other(tmp_path):
    shape = Table(required={"banned": Either((("legalities",), [str]))})
    assert read(written(tmp_path, 'banned = "legalities"\n'), shape) == {
        "banned": "legalities"
    }
    assert read(written(tmp_path, 'banned = ["a", "b"]\n'), shape) == {
        "banned": ["a", "b"]
    }
    assert (
        refusal(tmp_path, 'banned = "some"\n', shape)
        == "banned is 'some', which is none of the kinds it may be"
    )


def test_every_file_of_a_folder_is_read_by_name_and_no_folder_is_none(tmp_path):
    shape = Table(required={"version": VERSION, "code": str})
    written(tmp_path, 'version = 1\ncode = "b"\n', "b.toml")
    written(tmp_path, 'version = 1\ncode = "a"\n', "a.toml")
    written(tmp_path, "not read", "notes.txt")
    assert list(each(tmp_path, shape, name="code")) == ["a", "b"]
    assert each(tmp_path / "absent", shape) == {}


def test_a_file_that_names_itself_otherwise_than_its_file_name_is_refused(tmp_path):
    written(tmp_path, 'version = 1\ncode = "mtg"\n', "fab.toml")
    with pytest.raises(
        Unreadable, match=r"fab\.toml: code is 'mtg', and the file is named for 'fab'"
    ):
        each(tmp_path, Table(required={"version": VERSION, "code": str}), name="code")


def test_one_damaged_file_in_a_folder_is_an_error_and_is_not_skipped(tmp_path):
    written(tmp_path, 'version = 1\ncode = "a"\n', "a.toml")
    written(tmp_path, "version = ", "b.toml")
    with pytest.raises(Unreadable, match=r"b\.toml: is not TOML"):
        each(tmp_path, Table(required={"version": VERSION, "code": str}))


def test_a_curation_folder_that_is_not_there_is_refused_by_name(tmp_path):
    assert folder(tmp_path) == tmp_path
    with pytest.raises(Unreadable, match="nowhere: the curation folder is missing"):
        folder(tmp_path / "nowhere")


def test_the_folder_in_use_is_the_checkout_s_own_unless_another_is_given():
    assert folder(None).name == "curation"
    assert (folder(None).parent / "pyproject.toml").is_file()
