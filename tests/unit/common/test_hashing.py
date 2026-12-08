import hashlib
import json

import pytest
from hypothesis import given
from hypothesis import strategies as st

from riffle.common import hashing


def test_bytes_and_a_file_of_them_have_one_digest(tmp_path):
    body = b"riffle" * 400_000
    path = tmp_path / "body"
    path.write_bytes(body)
    assert (
        hashing.sha256(body) == hashing.sha256(path) == hashlib.sha256(body).hexdigest()
    )
    assert (
        hashing.sha256(b"")
        == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    )


def test_the_standard_s_own_example_serialises_as_it_says():
    euro, quote, backslash = chr(0x20AC), chr(0x22), chr(0x5C)
    text = (
        euro
        + "$"
        + chr(0x0F)
        + chr(0x0A)
        + "A'B"
        + quote
        + backslash
        + backslash
        + quote
        + "/"
    )
    value = {
        "numbers": [
            333333333.33333329,
            1e30,
            4.50,
            2e-3,
            0.000000000000000000000000001,
        ],
        "string": text,
        "literals": [None, True, False],
    }
    string = (
        euro
        + "$"
        + backslash
        + "u000f"
        + backslash
        + "nA'B"
        + backslash
        + quote
        + backslash * 4
    )
    string += backslash + quote + "/"
    assert hashing.canonical(value).decode() == (
        '{"literals":[null,true,false],'
        '"numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],'
        '"string":"' + string + '"}'
    )


@pytest.mark.parametrize(
    ("number", "text"),
    [
        (0.0, "0"),
        (-0.0, "0"),
        (1.0, "1"),
        (-1.5, "-1.5"),
        (100.0, "100"),
        (1e21, "1e+21"),
        (1e20, "100000000000000000000"),
        (0.000001, "0.000001"),
        (1e-7, "1e-7"),
        (9007199254740992, "9007199254740992"),
        (1.7976931348623157e308, "1.7976931348623157e+308"),
        (5e-324, "5e-324"),
    ],
)
def test_a_number_is_written_as_ecmascript_writes_it(number, text):
    assert hashing.canonical(number).decode() == text


def test_keys_sort_by_utf16_code_units_not_code_points():
    # The first is two code units, which sort before the second; by code point it sorts
    # after.
    astral, high = chr(0x1F600), chr(0xFB33)
    assert (
        hashing.canonical({high: 1, astral: 2, "a": 3}).decode()
        == f'{{"a":3,"{astral}":2,"{high}":1}}'
    )


def test_equal_values_have_one_canonical_form():
    assert hashing.canonical({"b": [1, 2], "a": "x"}) == hashing.canonical(
        {"a": "x", "b": [1, 2]}
    )


@pytest.mark.parametrize(
    "value", [float("nan"), float("inf"), {1: "a"}, b"bytes", object()]
)
def test_what_json_cannot_hold_is_refused(value):
    with pytest.raises((TypeError, ValueError)):
        hashing.canonical(value)


# Every JSON value canonical form writes. Its numbers are doubles, so they are read back
# as floats, and integers past 2**53, which it writes as doubles, are left out.
JSON = st.recursive(
    st.none()
    | st.booleans()
    | st.integers(-(2**53) + 1, 2**53 - 1)
    | st.floats(allow_nan=False, allow_infinity=False)
    | st.text(),
    lambda inner: st.lists(inner) | st.dictionaries(st.text(), inner),
)


@given(JSON)
def test_canonical_json_reads_back_as_the_value_and_writes_again_the_same(value):
    written = hashing.canonical(value)

    assert json.loads(written, parse_int=float) == value
    assert hashing.canonical(json.loads(written)) == written
