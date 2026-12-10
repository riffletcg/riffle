import json
from datetime import UTC, datetime, timedelta

import pytest

from riffle.sources import Outcome, Stamp, pace
from riffle.sources.state import State
from tests.providers import support
from tests.providers.support import NOW, Site, Store, build, defined, feed

BASE = "https://tcgcsv.com/tcgplayer"
PRICES = "1/10/prices"
URL = f"{BASE}/{PRICES}"
BUILT = datetime(2026, 12, 2, 8, tzinfo=UTC)


def rows(*results) -> bytes:
    return json.dumps(
        {"success": True, "errors": [], "results": list(results)}
    ).encode()


WHOLE = rows({"productId": 5, "marketPrice": 1.25, "subTypeName": "Normal"})
CATEGORIES = rows(
    {"categoryId": 1, "name": "Magic"},
    {"categoryId": 69, "name": "Comics"},
    {"name": "broken"},
)
GROUPS = rows(
    {"groupId": 10, "name": "Alpha", "modifiedOn": "2026-12-01T10:00:00.123"},
    {"groupId": 11, "name": "Beta", "modifiedOn": "2026-11-01T10:00:00"},
    {"groupId": 12, "name": "Gamma", "modifiedOn": "2026-11-01T10:00:00"},
    {"groupId": 13, "name": "Delta", "modifiedOn": "2026-11-01T10:00:00"},
)
OLD = datetime(2026, 11, 1, 10, tzinfo=UTC)


def catalogue() -> Store:
    store = Store().keep("last-updated", b"2026-12-02T08:00:00+0000\n", made=BUILT)
    return store.keep("categories", CATEGORIES).keep("1/groups", GROUPS)


def fetch(page, name=PRICES, url=URL):
    return support.fetch("tcgcsv", name, page, url, catalogue())


@pytest.mark.parametrize("case", support.SHARED)
def test_a_price_file_comes_to_each_outcome_every_source_shares(case):
    support.shared(
        case, "tcgcsv", lambda source: feed(source, PRICES), WHOLE, catalogue()
    )


def test_a_new_price_file_is_a_list_stamped_by_its_headers():
    modified = "Wed, 02 Dec 2026 08:01:00 GMT"

    fetched = fetch((200, WHOLE, {"Last-Modified": modified}))

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == Stamp(BUILT + timedelta(minutes=1), "last-modified")


def test_a_file_with_no_results_and_a_set_with_no_price_file_are_empty():
    assert fetch(rows()).outcome is Outcome.EMPTY
    assert fetch((404, b"")).outcome is Outcome.EMPTY


@pytest.mark.parametrize(
    ("body", "why"),
    [
        (WHOLE[:-4], "cut off"),
        (b'{"success": false, "errors": ["busy"]}', "it has no results"),
    ],
)
def test_a_file_that_is_not_the_whole_answer_is_partial(body, why):
    fetched = fetch(body)

    assert fetched.outcome is Outcome.PARTIAL
    assert why in fetched.detail


def test_a_product_file_is_stamped_by_its_set_s_change_and_its_zone_is_a_reading():
    fetched = fetch(
        rows({"productId": 5, "name": "Island"}),
        "1/10/products",
        f"{BASE}/1/10/products",
    )

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp.at == datetime(2026, 12, 1, 10, 0, 0, 123000, tzinfo=UTC)
    assert "names no zone" in fetched.stamp.basis


def test_the_rebuild_statement_is_a_list_stamped_by_itself_or_partial_when_not_a_time():
    url = "https://tcgcsv.com/last-updated.txt"

    stated = fetch(b"2026-12-02T08:00:00+0000\n", "last-updated", url)
    garbled = fetch(b"<html>busy</html>", "last-updated", url)

    assert stated.stamp == Stamp(BUILT, "the source's own statement")
    assert garbled.outcome is Outcome.PARTIAL
    assert "it is not a time" in garbled.detail


def test_feeds_use_source_numbers_prices_precede_products_and_comics_are_left_out():
    store = catalogue()
    store.keep("1/11/products", made=OLD, asked=NOW - timedelta(hours=2))
    store.keep("1/12/products", made=OLD, asked=NOW - timedelta(days=3))
    store.keep("1/10/products", made=OLD, asked=NOW - timedelta(hours=2))

    names = [each.name for each in build("tcgcsv", Site(), store).feeds()]

    assert names[:3] == ["last-updated", "categories", "1/groups"]
    assert names[3:7] == ["1/10/prices", "1/11/prices", "1/12/prices", "1/13/prices"]
    assert names[7:11] == [
        "1/13/products",
        "1/10/products",
        "1/12/products",
        "1/11/products",
    ], (
        "a set never kept, then one the source says changed, then one not asked for a "
        "while"
    )
    assert not any(name.startswith("69/") for name in names)


def test_a_product_file_is_asked_for_when_new_changed_or_aged_not_when_asked_lately():
    store = catalogue()
    store.keep("1/11/products", made=OLD, asked=NOW - timedelta(hours=2))
    store.keep("1/12/products", made=OLD, asked=NOW - timedelta(days=3))
    store.keep("1/10/products", made=OLD, asked=NOW - timedelta(hours=2))
    source = build("tcgcsv", Site(), store)

    checks = {
        number: source.check(feed(source, f"1/{number}/products"))
        for number in (10, 11, 12, 13)
    }

    assert [checks[number].new for number in (10, 11, 12, 13)] == [
        True,
        False,
        True,
        True,
    ]
    assert checks[10].why == "the source says its set changed"
    assert checks[13].why == "its set was never kept"


def test_a_file_is_asked_once_after_each_time_the_source_rebuilds():
    asked = build(
        "tcgcsv", Site(), catalogue().keep(PRICES, asked=BUILT + timedelta(hours=1))
    )
    not_yet = build(
        "tcgcsv", Site(), catalogue().keep(PRICES, asked=BUILT - timedelta(hours=1))
    )

    assert not asked.check(feed(asked, PRICES)).new
    assert not_yet.check(feed(not_yet, PRICES)).new
    assert asked.check(feed(asked, "last-updated")).new


def test_what_is_left_of_the_days_budget_goes_to_prices_before_products():
    limits = defined("tcgcsv").limits
    state = State()
    for _v in range(limits.daily - 10):
        state.budget.count(NOW, "prices")
    source = build("tcgcsv", Site(), catalogue(), state)
    kinds = {name: feed(source, name).kind for name in (PRICES, "1/10/products")}

    def allowed(name: str) -> bool:
        return pace.allow(
            limits, state.pace, state.budget, {}, name, NOW, kinds[name], ahead=10
        ).ok

    assert kinds == {PRICES: "prices", "1/10/products": "products"}
    assert allowed(PRICES)
    assert not allowed("1/10/products")


def test_the_games_the_definition_names_are_asked_before_every_other_category():
    listed = rows(
        {"categoryId": 3, "name": "Pokemon"},
        {"categoryId": 62, "name": "Flesh & Blood TCG"},
        {"categoryId": 1, "name": "Magic"},
    )
    store = Store().keep("categories", listed)
    for category in (1, 3, 62):
        store.keep(f"{category}/groups", rows({"groupId": 7}))

    names = [each.name for each in build("tcgcsv", Site(), store).feeds()]

    assert names[2:5] == ["1/groups", "62/groups", "3/groups"]
    assert names[5:8] == ["1/7/prices", "62/7/prices", "3/7/prices"]
