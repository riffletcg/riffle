from datetime import UTC, datetime, timedelta

import pytest

from riffle.sources import Outcome, Stamp
from tests.providers import support
from tests.providers.support import NOW, Site, Store, build, feed

BASE = "https://downloads.s3.cardmarket.com/productCatalog"
URL = f"{BASE}/priceGuide/price_guide_1.json"
WHOLE = (
    b'{"version": 1, "createdAt": "2026-12-02T02:45:12+0100", '
    b'"priceGuides": [{"idProduct": 1, "avg": 0.2}]}'
)
MADE = Stamp(datetime(2026, 12, 2, 1, 45, 12, tzinfo=UTC), "createdAt")


def fetch(page, name="price-guide/1", url=URL, store=None):
    return support.fetch("cardmarket", name, page, url, store)


@pytest.mark.parametrize("case", support.SHARED)
def test_a_price_guide_comes_to_each_outcome_every_source_shares(case):
    support.shared(
        case, "cardmarket", lambda source: feed(source, "price-guide/1"), WHOLE
    )


def test_a_new_price_guide_is_a_list_stamped_by_the_time_the_marketplace_made_it():
    fetched = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == MADE


def test_a_guide_with_no_rows_is_empty():
    fetched = fetch(
        b'{"version": 1, "createdAt": "2026-12-02T02:45:12+0100", "priceGuides": []}'
    )

    assert fetched.outcome is Outcome.EMPTY
    assert fetched.stamp == MADE


def test_a_refusal_for_a_file_never_served_is_empty_and_for_one_kept_is_partial():
    never = fetch((403, b"<Error>AccessDenied</Error>"))
    before = fetch(
        (403, b"<Error>AccessDenied</Error>"), store=Store().keep("price-guide/1")
    )

    assert never.outcome is Outcome.EMPTY
    assert before.outcome is Outcome.PARTIAL
    assert before.detail == "HTTP 403"


def test_a_guide_that_stops_before_its_end_is_partial():
    assert fetch(WHOLE[:-5]).outcome is Outcome.PARTIAL


def test_a_product_list_is_read_by_its_own_rows():
    url = f"{BASE}/productList/products_singles_16.json"
    body = (
        b'{"version": 1, "createdAt": "2026-12-02T02:45:12+0100", "products": '
        b'[{"idProduct": 9}]}'
    )

    assert fetch(body, "products-singles/16", url).outcome is Outcome.LIST
    assert (
        fetch(
            body.replace(b'[{"idProduct": 9}]', b"[]"), "products-singles/16", url
        ).outcome
        is Outcome.EMPTY
    )


def test_every_known_game_has_three_files_and_numbers_past_the_highest_are_looked_at():
    names = [listed.name for listed in build("cardmarket", Site()).feeds()]

    assert names[:3] == ["price-guide/1", "products-singles/1", "products-nonsingles/1"]
    assert "price-guide/accessories" in names
    assert names[-5:] == [f"price-guide/{number}" for number in range(23, 28)]
    assert "products-singles/23" not in names


def test_a_number_with_no_known_game_is_asked_only_now_and_then():
    lately = build(
        "cardmarket",
        Site(),
        Store().keep("price-guide/23", asked=NOW - timedelta(hours=3)),
    )
    long_ago = build(
        "cardmarket",
        Site(),
        Store().keep("price-guide/23", asked=NOW - timedelta(days=2)),
    )

    assert not lately.check(feed(lately, "price-guide/23")).new
    assert long_ago.check(feed(long_ago, "price-guide/23")).new
    assert lately.check(feed(lately, "price-guide/1")).new


def test_a_guide_found_under_a_number_with_no_known_game_is_kept_and_says_so():
    fetched = fetch(WHOLE, "price-guide/23", f"{BASE}/priceGuide/price_guide_23.json")

    assert fetched.outcome is Outcome.LIST
    assert fetched.detail == "a game the definition does not name is sold as number 23"
