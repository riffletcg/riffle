import gzip
import lzma

import pytest

from riffle.sources import bodies
from tests.providers.support import zipped


def test_a_whole_gzip_file_has_no_problem_and_a_cut_or_corrupt_one_says_which():
    whole = gzip.compress(b"x" * 100_000)

    assert bodies.gzip_problem(whole, 1 << 20) == ""
    assert "cut off" in bodies.gzip_problem(whole[:-9], 1 << 20)
    assert "corrupt" in bodies.gzip_problem(
        whole[:20] + b"\xff" * 40 + whole[60:], 1 << 20
    )
    assert bodies.gzip_problem(b"plain", 1 << 20) == "it is not gzip"


def test_every_member_of_a_gzip_file_is_read_and_anything_after_the_last_is_corrupt():
    one, two = gzip.compress(b"a" * 600), gzip.compress(b"b" * 600)

    assert bodies.gzip_problem(one + two, 1 << 20) == ""
    assert "cut off" in bodies.gzip_problem(one + two[:-9], 1 << 20)
    assert "past the limit of 1,000 bytes" in bodies.gzip_problem(one + two, 1000)
    assert "corrupt" in bodies.gzip_problem(one + b"trailing junk", 1 << 20)


def test_a_gzip_stream_in_pieces_unpacks_chunk_by_chunk_and_knows_where_members_end():
    many = gzip.compress(b"\0" * (3 << 20)) + gzip.compress(b"b" * 10)
    inflater = bodies.Inflater(4 << 20)
    steps = []

    for start in range(0, len(many), 4096):
        steps += inflater.pieces(many[start : start + 4096])
        assert inflater.whole == (start + 4096 >= len(many))

    assert b"".join(steps) == b"\0" * (3 << 20) + b"b" * 10
    assert max(map(len, steps)) == bodies.CHUNK
    with pytest.raises(bodies.PastLimit, match="past the limit of 1,000 bytes"):
        list(bodies.Inflater(1000).pieces(many))


@pytest.mark.parametrize(
    ("pack", "problem"),
    [(gzip.compress, bodies.gzip_problem), (lzma.compress, bodies.xz_problem)],
)
def test_a_compressed_file_that_unpacks_past_its_limit_is_refused(pack, problem):
    assert "past the limit of 1,000 bytes" in problem(pack(b"\0" * (4 << 20)), 1000)


def test_a_whole_xz_file_has_no_problem_and_a_cut_one_or_another_format_says_so():
    whole = lzma.compress(b"y" * 100_000)

    assert bodies.xz_problem(whole, 1 << 20) == ""
    assert "cut off" in bodies.xz_problem(whole[:-12], 1 << 20)
    assert bodies.xz_problem(b"not xz at all", 1 << 20) == "it is not xz"


def test_a_json_document_is_judged_whole_by_how_it_opens_and_closes():
    assert bodies.json_problem(b' {"data": []} \n') == ""
    assert "cut off" in bodies.json_problem(b'{"data": [1, 2')
    assert "does not open" in bodies.json_problem(b"<html>busy</html>")


def test_markup_a_server_wraps_a_document_in_is_taken_off():
    wrapper = (b"<html><body>", b"</body></html>")

    assert (
        bodies.unwrapped(b'<html><body>{"a": 1}</body></html>\n', wrapper)
        == b'{"a": 1}'
    )
    assert bodies.unwrapped(b'{"a": 1}', wrapper) == b'{"a": 1}'


def test_a_small_documents_rows_are_missing_empty_or_there():
    assert bodies.rows(b'{"data": [1]}', "data") == ("", "")
    assert bodies.rows(b'{"meta": {"a": 1}, "data": []}', "data") == (
        "",
        "its data holds nothing",
    )
    assert bodies.rows(b'{"data": null}', "data") == ("", "its data holds nothing")
    assert bodies.rows(b'{"error": "busy"}', "data") == ("it has no data", "")
    assert bodies.rows(b'{"data": [}', "data") == ("it is not JSON", "")
    assert bodies.rows(b'{"data": [' + b"1," * 5000 + b"1]}", "data") == ("", ""), (
        "a large one is not parsed"
    )


def test_a_stamp_is_read_only_from_the_object_a_document_opens_with():
    nested = (
        b'{"data": [{"meta": {"created_at": "wrong"}}], "meta": {"created_at": "also '
        b'wrong"}}'
    )

    assert bodies.first_object(
        b'{"meta": {"created_at": "2026-12-02 03:00:00"}, "data": [', "meta"
    ) == {"created_at": "2026-12-02 03:00:00"}
    assert bodies.first_object(nested, "meta") == {}


def test_a_documents_leading_fields_stop_at_its_first_nested_value():
    start = (
        b'{"version": 1, "createdAt": "2026-12-02T02:45:12+0100", "priceGuides": '
        b'[{"createdAt": "x"'
    )

    assert bodies.leading_fields(start) == {
        "version": 1,
        "createdAt": "2026-12-02T02:45:12+0100",
    }
    assert bodies.leading_fields(b"[1, 2]") == {}


def test_a_zip_is_opened_checked_and_read_within_limits():
    archive = bodies.open_zip(zipped({"a.txt": b"hello", "b.txt": b"\0" * 5000}))

    assert bodies.open_zip(b"not a zip") is None
    assert bodies.zip_damage(archive, 10_000) == ""
    assert "b.txt unpacks to 5,000 bytes" in bodies.zip_damage(archive, 1000)
    assert bodies.zip_entry(archive, "a.txt", 1000) == b"hello"
    assert "past the limit" in bodies.zip_entry(archive, "b.txt", 1000)
    assert bodies.held(archive) == "a.txt, b.txt"


def test_a_zip_with_a_damaged_file_names_it():
    data = bytearray(zipped({"prices.txt": bytes(range(256)) * 40}))
    data[60:70] = b"\xff" * 10

    archive = bodies.open_zip(bytes(data))

    assert archive is None or "damaged" in bodies.zip_damage(archive, 1 << 20)
