import gzip
from datetime import UTC, datetime

import pytest

from riffle.sources import Outcome, Stamp
from tests.providers import support
from tests.providers.support import Site, build, feed

URL = "https://manapool.com/api/v1/prices/singles"
WHOLE = (
    b'{"meta": {"as_of": "2026-12-02T08:23:47.529Z"}, "data": [{"name": "Island", '
    b'"price_cents": 25}]}'
)
MADE = Stamp(datetime(2026, 12, 2, 8, 23, 47, 529000, tzinfo=UTC), "meta.as_of")


def fetch(page):
    return support.fetch("manapool", "singles", page)


@pytest.mark.parametrize("case", support.SHARED)
def test_a_price_list_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "manapool", lambda source: feed(source, "singles"), WHOLE)


def test_a_new_price_list_is_a_list_stamped_by_the_time_it_says_it_was_made():
    fetched = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == MADE
    assert fetched.body == WHOLE


def test_a_compressed_price_list_is_read_through_its_encoding_and_returned_as_served():
    packed = gzip.compress(WHOLE)

    fetched = fetch((200, packed, {"Content-Encoding": "gzip"}))

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == MADE
    assert fetched.body == packed


def test_a_price_list_with_no_rows_is_empty():
    fetched = fetch(b'{"meta": {"as_of": "2026-12-02T08:23:47.529Z"}, "data": []}')

    assert fetched.outcome is Outcome.EMPTY
    assert fetched.detail == "its data holds nothing"
    assert fetched.stamp == MADE


@pytest.mark.parametrize(
    ("body", "why"),
    [
        (WHOLE[:-20], "it does not close as JSON: it is cut off"),
        (b'{"error": "maintenance"}', "it has no data"),
        (b"<html>Service unavailable</html>", "it does not open as JSON"),
    ],
)
def test_a_price_list_that_is_not_the_whole_document_is_partial_and_says_what_is_wrong(
    body, why
):
    fetched = fetch(body)

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail == why


def test_a_price_list_that_does_not_say_when_it_was_made_is_kept_with_a_note():
    fetched = fetch(b'{"data": [{"name": "Island"}]}')

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp.basis == "fetched"
    assert "does not say when it was made" in fetched.detail


def test_the_lists_are_singles_variants_and_sealed_each_asked_conditionally():
    source = build("manapool", Site())

    assert [listed.name for listed in source.feeds()] == [
        "singles",
        "variants",
        "sealed",
    ]
    assert all(source.check(listed).new for listed in source.feeds())


def test_a_list_whose_compression_is_damaged_is_partial_and_not_an_error():
    fetched = fetch((200, gzip.compress(WHOLE)[:-12], {"Content-Encoding": "gzip"}))

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail == "the body ends before its gzip stream does"
