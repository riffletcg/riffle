"""Parsing: each capture read once into rows, keyed by its digest and its parser.

Its shape is watched.
"""

import gzip
import json
import lzma
import re
from datetime import timedelta

import pyarrow.parquet as pq
import pytest

from riffle import build
from riffle.build import parsing
from riffle.build.project import Column, Feed
from riffle.captures import places, reading
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files
from riffle.common.errors import Unreadable
from tests.providers.support import NOW
from tests.unit.captures.support import fetched

DAY = timedelta(days=1)


def feed(
    table: str = "prices__v2",
    version: int = 2,
    rows: str = "$.prices[*]",
    **columns: str,
) -> Feed:
    """Declare a feed; a column whose type ends in ! is required."""
    read = tuple(
        Column(name, kind.removesuffix("!"), kind.endswith("!"), "example")
        for name, kind in columns.items()
    )
    return Feed("example", table, re.compile("prices"), version, rows, read)


CENTS = feed(name="varchar!", cents="bigint!")
UNITS = feed("prices__v1", 1, name="varchar!", units="bigint!")


def kept(root, payload, at=NOW, named="prices"):
    """Keep a payload as a capture of the made-up source, and return the capture."""
    body = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
    with Writer(files.layout(root), "example", places.PUBLIC, COLLECTOR) as writer:
        writer.exchange(
            named, fetched(f"https://lists.example/{named}", body, at), at, at
        )
    return reading.captures("example", named, root=root)[-1]


def read(parsed: build.Parsed) -> list[dict]:
    return pq.read_table(parsed.path).to_pylist()


def priced(**prices):
    return {
        "prices": [{"name": name, "cents": cents} for name, cents in prices.items()]
    }


def test_a_capture_is_parsed_into_rows_in_a_file_keyed_by_its_digest_and_its_parser(
    tmp_path,
):
    capture = kept(tmp_path, priced(bolt=150, ring=None))

    (parsed,) = parsing.parse([capture], [CENTS], root=tmp_path)

    assert (
        parsed.path
        == tmp_path / "parsed" / "example" / CENTS.parser / f"{capture.sha256}.parquet"
    )
    assert parsed.table == "prices__v2"
    assert read(parsed) == [
        {"name": "bolt", "cents": 150},
        {"name": "ring", "cents": None},
    ]


def test_the_parsed_form_says_which_capture_it_is_of_and_what_shape_it_had(tmp_path):
    capture = kept(tmp_path, priced(bolt=150))

    (parsed,) = parsing.parse([capture], [CENTS], root=tmp_path)

    said = {
        key.decode(): value.decode()
        for key, value in pq.read_metadata(parsed.path).metadata.items()
    }
    assert said["riffle.source"] == "example"
    assert said["riffle.feed"] == "prices"
    assert said["riffle.stamp"] == "2026-12-02T12:00:00Z"
    assert said["riffle.sha256"] == capture.sha256
    assert said["riffle.table"] == "prices__v2"
    assert said["riffle.shape"] == parsed.shape
    assert (
        json.loads(said["riffle.paths"])
        == parsed.paths
        == {"cents": "number", "name": "text"}
    )


def test_a_capture_is_parsed_once(tmp_path, monkeypatch):
    capture = kept(tmp_path, priced(bolt=150))
    (first,) = parsing.parse([capture], [CENTS], root=tmp_path)
    written = first.path.stat().st_mtime_ns

    def never(*_args, **_more):
        raise AssertionError("the capture was read again")

    monkeypatch.setattr(reading, "load", never)
    (again,) = parsing.parse([capture], [CENTS], root=tmp_path)

    assert again == first
    assert again.path.stat().st_mtime_ns == written


def test_a_parser_reading_something_else_has_another_name_and_parses_the_capture_again(
    tmp_path,
):
    capture = kept(tmp_path, priced(bolt=150))
    wider = feed(name="varchar!", cents="double!")

    (first,) = parsing.parse([capture], [CENTS], root=tmp_path)
    (second,) = parsing.parse([capture], [wider], root=tmp_path)

    assert (
        CENTS.parser
        != wider.parser
        != feed(rows="$.prices.*", name="varchar!", cents="bigint!").parser
    )
    assert CENTS.parser.startswith("prices__v2-")
    assert first.path != second.path and first.path.exists() and second.path.exists()
    assert read(second) == [{"name": "bolt", "cents": 150.0}]


def test_the_shape_is_a_fingerprint_of_the_fields_and_their_kinds_whatever_the_values(
    tmp_path,
):
    one = kept(tmp_path, priced(bolt=150), NOW - DAY)
    other = kept(tmp_path, priced(lotus=900_000, ring=20))
    wider = kept(
        tmp_path, {"prices": [{"name": "bolt", "cents": 1, "foil": True}]}, NOW + DAY
    )

    first, second, third = parsing.parse([one, other, wider], [CENTS], root=tmp_path)

    assert first.shape == second.shape != third.shape
    assert re.fullmatch("[0-9a-f]{64}", first.shape)
    assert third.paths == {"cents": "number", "foil": "boolean", "name": "text"}


@pytest.mark.parametrize(
    ("payload", "wrong"),
    [
        ({"prices": [{"name": "bolt", "pence": 150}]}, "cents is missing"),
        (
            {"prices": [{"name": "bolt", "cents": "dear"}]},
            "cents is text where a number is read",
        ),
        (
            {"prices": [{"name": {"en": "bolt"}, "cents": 1}]},
            "name is a record or a list where text is read",
        ),
        (
            {"prices": [{"name": "bolt", "cents": [1, 2]}]},
            "cents is a record or a list where a number is read",
        ),
    ],
)
def test_a_changed_shape_is_refused_and_the_field_in_the_way_is_named(
    tmp_path, payload, wrong
):
    capture = kept(tmp_path, payload)

    with pytest.raises(build.ShapeChanged) as refused:
        parsing.parse([capture], [CENTS], root=tmp_path)

    assert str(refused.value) == (
        "the capture of example prices made 2026-12-02T12:00:00Z (sha256 "
        f"{capture.sha256}) has a shape no staging model reads. prices__v2: {wrong}. "
        "Add a version of the staging model for the new shape, or set the capture "
        "aside in curation."
    )
    assert not (tmp_path / "parsed").exists() or not list(
        (tmp_path / "parsed").rglob("*.parquet")
    )


def test_a_capture_fits_the_newest_version_of_its_feeds_shape_that_it_can(tmp_path):
    old = kept(tmp_path, {"prices": [{"name": "bolt", "units": 2}]}, NOW - DAY)
    new = kept(tmp_path, priced(bolt=150))

    first, second = parsing.parse([old, new], [CENTS, UNITS], root=tmp_path)

    assert (first.table, second.table) == ("prices__v1", "prices__v2")
    assert read(first) == [{"name": "bolt", "units": 2}]


def test_a_capture_that_fits_no_version_says_why_for_each(tmp_path):
    capture = kept(tmp_path, {"prices": [{"name": "bolt"}]})

    with pytest.raises(
        build.ShapeChanged,
        match=r"prices__v2: cents is missing\. prices__v1: units is missing\.",
    ):
        parsing.parse([capture], [CENTS, UNITS], root=tmp_path)


def test_a_field_a_model_does_not_read_and_a_missing_optional_one_change_nothing(
    tmp_path,
):
    loose = feed(name="varchar!", cents="bigint", note="varchar")
    capture = kept(tmp_path, {"prices": [{"name": "bolt", "extra": {"deep": [1]}}]})

    (parsed,) = parsing.parse([capture], [loose], root=tmp_path)

    assert read(parsed) == [{"name": "bolt", "cents": None, "note": None}]
    assert parsed.paths == {"extra.deep[]": "number", "name": "text"}


def test_a_number_reads_as_text_and_a_field_that_is_always_null_fits_any_kind(tmp_path):
    texts = feed(name="varchar!", cents="varchar!")
    capture = kept(tmp_path, {"prices": [{"name": None, "cents": 5}]})

    (parsed,) = parsing.parse([capture], [texts], root=tmp_path)

    assert read(parsed) == [{"name": None, "cents": "5"}]
    assert parsed.paths == {"cents": "number", "name": "null"}


def test_rows_are_read_from_a_list_a_line_each_or_a_record_of_rows_by_name(tmp_path):
    rows = [{"name": "bolt", "cents": 1}, {"name": "ring", "cents": 2}]
    listed = kept(tmp_path, rows, NOW - DAY, "listed")
    lines = kept(
        tmp_path, "\n".join(json.dumps(row) for row in rows).encode(), NOW, "lines"
    )
    by_name = kept(
        tmp_path, {"data": {"BLT": rows[0], "RNG": rows[1]}}, NOW + DAY, "named"
    )
    whole = Feed(
        "example", "whole__v1", re.compile("listed|lines"), 1, "$[*]", CENTS.columns
    )
    named = Feed(
        "example", "named__v1", re.compile("named"), 1, "$.data.*", CENTS.columns
    )

    found = parsing.parse([listed, lines, by_name], [whole, named], root=tmp_path)

    assert [read(each) for each in found] == [rows, rows, rows]
    assert [each.table for each in found] == ["whole__v1", "whole__v1", "named__v1"]


@pytest.mark.parametrize("pack", [gzip.compress, lzma.compress])
def test_a_payload_served_packed_is_unpacked(tmp_path, pack):
    capture = kept(tmp_path, pack(json.dumps(priced(bolt=150)).encode()))

    (parsed,) = parsing.parse([capture], [CENTS], root=tmp_path)

    assert read(parsed) == [{"name": "bolt", "cents": 150}]


def test_a_payload_that_does_not_unpack_is_said_to_be_unreadable(tmp_path):
    capture = kept(tmp_path, gzip.compress(b"{}")[:-6])

    with pytest.raises(Unreadable, match="does not unpack"):
        parsing.parse([capture], [CENTS], root=tmp_path)


def test_a_payload_that_unpacks_past_the_most_a_capture_may_be_is_refused(
    tmp_path, monkeypatch
):
    capture = kept(tmp_path, gzip.compress(json.dumps(priced(bolt=150)).encode()))
    monkeypatch.setattr(reading, "MOST", 8)

    with pytest.raises(Unreadable, match="unpacks past 8 bytes"):
        parsing.parse([capture], [CENTS], root=tmp_path)


def test_a_payload_that_is_not_rows_is_said_to_be_unreadable(tmp_path):
    capture = kept(tmp_path, b"<html>not found</html>")

    with pytest.raises(Unreadable, match="example prices"):
        parsing.parse([capture], [CENTS], root=tmp_path)


def test_a_payload_with_no_rows_fits_and_parses_to_none(tmp_path):
    capture = kept(tmp_path, {"prices": []})

    (parsed,) = parsing.parse([capture], [CENTS], root=tmp_path)

    assert read(parsed) == []
    assert parsed.paths == {}


def test_nested_fields_are_read_as_declared_and_a_record_by_name_counts_as_one_path(
    tmp_path,
):
    nested = feed(
        name="varchar!",
        faces="struct(name varchar, colors varchar[])[]",
        legalities="map(varchar, varchar)",
        contents="json",
    )
    capture = kept(
        tmp_path,
        {
            "prices": [
                {
                    "name": "bolt",
                    "faces": [{"name": "front", "colors": ["R"], "power": 1}],
                    "legalities": {"modern": "legal", "legacy": "banned"},
                    "contents": {"card": [{"uuid": "a"}]},
                }
            ]
        },
    )

    (parsed,) = parsing.parse([capture], [nested], root=tmp_path)

    (row,) = read(parsed)
    assert row["faces"] == [{"name": "front", "colors": ["R"]}]
    assert dict(row["legalities"]) == {"modern": "legal", "legacy": "banned"}
    assert json.loads(row["contents"]) == {"card": [{"uuid": "a"}]}
    assert parsed.paths == {
        "contents": "any",
        "faces[].colors[]": "text",
        "faces[].name": "text",
        "faces[].power": "number",
        "legalities.*": "text",
        "name": "text",
    }


def test_a_scalar_where_a_record_is_read_is_refused(tmp_path):
    nested = feed(name="varchar!", faces="struct(name varchar)[]")
    capture = kept(tmp_path, {"prices": [{"name": "bolt", "faces": "none"}]})

    with pytest.raises(
        build.ShapeChanged, match="faces is text where a record or a list is read"
    ):
        parsing.parse([capture], [nested], root=tmp_path)


def test_a_capture_of_a_feed_no_model_reads_has_no_parsed_form(tmp_path):
    capture = kept(tmp_path, {"anything": 1}, named="stock")

    assert parsing.parse([capture], [CENTS], root=tmp_path) == []


def test_a_file_that_is_not_the_captures_parsed_form_is_said_to_be_unreadable(tmp_path):
    capture = kept(tmp_path, priced(bolt=150))
    other = kept(tmp_path, priced(ring=20), NOW + DAY)
    first, second = parsing.parse([capture, other], [CENTS], root=tmp_path)
    second.path.replace(first.path)

    with pytest.raises(Unreadable, match="delete it and parse again"):
        parsing.parse([capture], [CENTS], root=tmp_path)


def test_notices_say_what_each_captures_shape_gained_lost_or_changed_since_the_last(
    tmp_path,
):
    loose = feed(name="varchar!", cents="varchar")
    captures = [
        kept(
            tmp_path, {"prices": [{"name": "bolt", "cents": 1, "old": True}]}, NOW - DAY
        ),
        kept(tmp_path, {"prices": [{"name": "bolt", "cents": 2, "old": False}]}, NOW),
        kept(
            tmp_path,
            {"prices": [{"name": "bolt", "cents": "2.00", "new": 1}]},
            NOW + DAY,
        ),
    ]

    parsed = parsing.parse(reversed(captures), [loose], root=tmp_path)

    assert build.notices(parsed) == [
        f"example prices made 2026-12-03T12:00:00Z (sha256 {captures[2].sha256}): "
        "gained new; lost old; cents was a number and is text"
    ]


def test_a_shape_that_only_fills_in_a_field_that_was_empty_is_no_notice(tmp_path):
    loose = feed(name="varchar!", cents="bigint")
    captures = [
        kept(tmp_path, {"prices": [{"name": "bolt", "cents": None}]}, NOW - DAY),
        kept(tmp_path, {"prices": [{"name": "bolt", "cents": 2}]}, NOW),
    ]

    assert build.notices(parsing.parse(captures, [loose], root=tmp_path)) == []


def test_a_payload_past_the_sample_size_has_its_shape_read_from_a_sample(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(parsing, "SAMPLED_ABOVE", 2)
    capture = kept(tmp_path, priced(bolt=1, ring=2, lotus=3, mox=4))

    (parsed,) = parsing.parse([capture], [CENTS], root=tmp_path)

    assert len(read(parsed)) == 4
    assert parsed.paths == {"cents": "number", "name": "text"}


def test_a_record_by_name_whose_values_hold_different_things_is_read_as_what_all_fit(
    tmp_path,
):
    named = feed(
        name="varchar!",
        ids="map(varchar, varchar[])",
        counts="map(varchar, struct(common bigint, rare bigint))",
        said="map(varchar, json)",
    )
    capture = kept(
        tmp_path,
        {
            "prices": [
                {
                    "name": "bolt",
                    "ids": {"tcgplayer": ["1", "2"], "cardmarket": ["3"]},
                    "counts": {"draft": {"common": 10}, "set": {"rare": 1}},
                    "said": {"one": 1, "two": "two"},
                }
            ]
        },
    )

    (parsed,) = parsing.parse([capture], [named], root=tmp_path)

    (row,) = read(parsed)
    assert dict(row["ids"]) == {"tcgplayer": ["1", "2"], "cardmarket": ["3"]}
    assert dict(row["counts"]) == {
        "draft": {"common": 10, "rare": None},
        "set": {"common": None, "rare": 1},
    }
    assert parsed.paths["ids.*[]"] == "text"
    assert (parsed.paths["counts.*.common"], parsed.paths["counts.*.rare"]) == (
        "number",
        "number",
    )
    assert parsed.paths["said.*"] == "any"
