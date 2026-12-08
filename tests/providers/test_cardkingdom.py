from datetime import UTC, datetime

import pytest

from riffle.sources import Outcome
from riffle.sources.cardkingdom import local
from tests.providers import support
from tests.providers.support import NOW, Site, Store, build, feed

URL = "https://api.cardkingdom.com/api/v2/pricelist"
ROWS = b'"data": [{"id": 1, "name": "Island", "price_retail": "0.25"}]}'
WHOLE = (
    b'{"meta": {"created_at": "2026-12-02 03:08:38", "base_url": '
    b'"https://www.cardkingdom.com/"}, ' + ROWS
)
MADE = datetime(2026, 12, 2, 11, 8, 38, tzinfo=UTC)
ZONE = "America/Los_Angeles"


def fetch(page):
    return support.fetch("cardkingdom", "pricelist", page)


@pytest.mark.parametrize("case", support.SHARED)
def test_a_price_list_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "cardkingdom", lambda source: feed(source, "pricelist"), WHOLE)


def test_a_new_price_list_is_a_list_and_its_zoneless_time_is_in_the_vendors_zone():
    fetched = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp.at == MADE
    assert (
        fetched.stamp.basis == f"meta.created_at, which names no zone, read as {ZONE}"
    )


def test_a_list_wrapped_in_markup_is_read_and_handed_back_as_served():
    wrapped = b"<html><head></head><body>" + WHOLE + b"</body></html>"

    fetched = fetch(wrapped)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp.at == MADE
    assert fetched.body == wrapped


@pytest.mark.parametrize("rows", [b"null", b"[]"])
def test_a_price_list_with_no_rows_is_empty(rows):
    fetched = fetch(
        b'{"meta": {"created_at": "2026-12-02 03:08:38"}, "data": ' + rows + b"}"
    )

    assert fetched.outcome is Outcome.EMPTY
    assert fetched.stamp.at == MADE


def test_a_price_list_that_stops_before_its_end_is_partial():
    fetched = fetch(WHOLE[:-10])

    assert fetched.outcome is Outcome.PARTIAL
    assert "cut off" in fetched.detail


def test_a_time_in_the_hour_the_clocks_go_back_says_so_and_takes_the_earlier_reading():
    stamp = local("2026-11-01 01:30:00", ZONE)

    assert stamp.at == datetime(2026, 11, 1, 8, 30, tzinfo=UTC)
    assert "the clocks changed" in stamp.basis
    assert local("soon", ZONE) is None
    assert local("2026-12-02T03:08:38-08:00", ZONE).at == MADE


def check(page, store=None):
    site = Site({URL: page})
    source = build("cardkingdom", site, store)
    return source.check(feed(source, "pricelist")), site


def test_checking_reads_only_the_start_of_a_list_and_finds_the_kept_one_not_new():
    long = WHOLE[:-2] + b', {"id": 2}' * 2000 + b"]}"

    checked, site = check(long, Store().keep("pricelist", made=MADE))

    assert not checked.new
    assert checked.stamp.at == MADE
    assert len(site.asked) == 1
    assert "If-None-Match" not in site.asked[0].headers


def test_checking_finds_a_list_made_at_another_time_new():
    checked, _site = check(
        WHOLE, Store().keep("pricelist", made=datetime(2026, 12, 1, 11, tzinfo=UTC))
    )

    assert checked.new
    assert checked.stamp.at == MADE


def test_a_list_that_says_it_is_from_the_future_is_read_whole():
    ahead = WHOLE.replace(b"2026-12-02 03:08:38", b"2026-12-02 09:00:00")

    checked, _site = check(
        ahead, Store().keep("pricelist", made=datetime(2026, 12, 2, 17, tzinfo=UTC))
    )

    assert checked.new
    assert "future" in checked.why


def test_a_throttled_check_asks_for_no_fetch_and_hands_back_the_exchange_to_record():
    checked, site = check((429, b"", {"Retry-After": "600"}))

    assert not checked.new
    assert checked.fetched.outcome is Outcome.THROTTLED
    assert (checked.fetched.not_before - NOW).total_seconds() == 600
    assert len(site.asked) == 1


@pytest.mark.parametrize(
    "page", [b'{"data": [{"id": 1}]}', (200, b"not gzip", {"Content-Encoding": "gzip"})]
)
def test_a_start_that_does_not_say_when_the_list_was_made_means_the_whole_list_is_read(
    page,
):
    checked, _site = check(page, Store().keep("pricelist", made=MADE))

    assert checked.new
    assert checked.stamp is None
