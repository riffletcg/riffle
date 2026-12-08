from datetime import UTC, datetime, timedelta

import pytest

from riffle.common import hashing
from riffle.sources.contract import Feed, Outcome, Request, Stamp
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading, by_status, settle

NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)
FEED = Feed("feed", "https://example.test/feed")
REQUEST = Request("GET", FEED.url, ())


def answer(status, body=b"rows", headers=(), **more):
    return Exchange(REQUEST, f"HTTP/1.1 {status} X", tuple(headers), body, **more)


def come_to(exchange, read=lambda exchange: Reading(), **more):
    return settle(exchange, FEED, NOW, read, **more)


def test_new_content_is_a_list_stamped_by_its_last_modified_header():
    fetched = come_to(
        answer(200, headers=[("Last-Modified", "Wed, 02 Dec 2026 09:00:00 GMT")])
    )

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == Stamp(NOW - timedelta(hours=3), "last-modified")
    assert fetched.body == b"rows"


def test_an_answer_without_a_time_is_stamped_by_its_fetch_and_says_so():
    assert come_to(answer(200)).stamp == Stamp(NOW, "fetched")


def test_the_sources_own_stamp_wins_over_the_headers():
    made = Stamp(NOW - timedelta(days=1), "meta.as_of")

    assert come_to(answer(200), lambda exchange: Reading(stamp=made)).stamp == made


def test_the_same_bytes_as_the_last_capture_are_unchanged():
    assert (
        come_to(answer(200), last_sha256=hashing.sha256(b"rows")).outcome
        is Outcome.UNCHANGED
    )


def test_a_304_is_not_modified():
    assert come_to(answer(304, None)).outcome is Outcome.NOT_MODIFIED


def test_a_valid_answer_with_nothing_in_it_is_empty_and_says_what_it_lacks():
    fetched = come_to(
        answer(200), lambda exchange: Reading(empty="its data holds nothing")
    )

    assert fetched.outcome is Outcome.EMPTY
    assert fetched.detail == "its data holds nothing"


def test_a_status_by_which_the_source_says_it_has_nothing_is_empty():
    assert come_to(answer(404)).outcome is Outcome.EMPTY


@pytest.mark.parametrize(
    ("header", "until"),
    [
        ("600", NOW + timedelta(minutes=10)),
        ("Wed, 02 Dec 2026 13:00:00 GMT", NOW + timedelta(hours=1)),
    ],
)
def test_a_429_is_throttled_until_its_retry_after_in_either_form(header, until):
    fetched = come_to(answer(429, headers=[("Retry-After", header)]))

    assert fetched.outcome is Outcome.THROTTLED
    assert fetched.not_before == until


def test_an_answer_with_retry_after_or_a_status_the_source_throttles_by_is_throttled():
    assert (
        come_to(answer(200, headers=[("Retry-After", "60")])).outcome
        is Outcome.THROTTLED
    )
    refused = come_to(answer(403), throttles=(403,))
    assert refused.outcome is Outcome.THROTTLED
    assert refused.not_before is None, (
        "with no wait named, the pace's own pauses decide"
    )


def test_no_response_and_a_server_error_are_transport():
    lost = come_to(Exchange(REQUEST, error="connection reset"))

    assert lost.outcome is Outcome.TRANSPORT
    assert lost.detail == "connection reset"
    assert lost.status_line is None
    assert come_to(answer(503)).outcome is Outcome.TRANSPORT


def test_a_body_cut_short_is_partial_and_the_reader_is_not_asked():
    def read(exchange):
        raise AssertionError("a cut body is not read")

    fetched = come_to(answer(200, cut="the answer broke off after 2 bytes"), read)

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail == "the answer broke off after 2 bytes"


def test_a_whole_answer_that_lacks_something_is_partial_and_names_it():
    fetched = come_to(answer(200), lambda exchange: Reading(missing="it has no data"))

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail == "it has no data"


def test_a_redirect_is_partial_names_where_it_points_and_is_not_followed():
    fetched = come_to(answer(301, b"", [("Location", "https://elsewhere.test/")]))

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail == "HTTP 301 to https://elsewhere.test/, not followed"


def test_a_status_nobody_planned_for_is_partial_and_names_itself():
    assert come_to(answer(403)).detail == "HTTP 403"
    assert come_to(answer(403)).outcome is Outcome.PARTIAL


def test_a_request_that_was_never_sent_is_partial_and_says_why():
    fetched = come_to(
        Exchange(REQUEST, refused="elsewhere.test is not a host this source names")
    )

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail.startswith("not asked: elsewhere.test")


def test_a_kept_answer_can_carry_a_note_for_a_person():
    fetched = come_to(
        answer(200), lambda exchange: Reading(note="two files have no rule yet")
    )

    assert fetched.outcome is Outcome.LIST
    assert fetched.detail == "two files have no rule yet"


def test_a_status_alone_decides_an_answer_and_a_success_is_left_to_the_reader():
    throttled = by_status(answer(429, headers=[("Retry-After", "60")]), FEED, NOW)

    assert throttled.outcome is Outcome.THROTTLED
    assert throttled.not_before == NOW + timedelta(seconds=60)
    assert by_status(answer(200), FEED, NOW) is None
