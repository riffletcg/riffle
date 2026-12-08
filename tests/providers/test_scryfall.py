import gzip
import json
from datetime import UTC, datetime

import pytest

from riffle.sources import Outcome, Stamp
from tests.providers import support
from tests.providers.support import Site, Store, build, feed

INDEX_URL = "https://api.scryfall.com/bulk-data"
FILE_URL = (
    "https://data.scryfall.io/default-cards/default-cards-20261202100518.jsonl.gz"
)
UPDATED = datetime(2026, 12, 2, 10, 5, 18, 123000, tzinfo=UTC)
UPDATED_AT = "2026-12-02T10:05:18.123+00:00"
WHOLE = gzip.compress(b'{"id": "a", "name": "Island"}\n{"id": "b", "name": "Swamp"}\n')
BULK = "bulk/default_cards"
RULINGS_URL = "https://data.scryfall.io/rulings/rulings-20261202100518.json"
RULINGS = (
    b'[{"oracle_id": "o", "source": "wotc", "published_at": "2026-12-01", "comment": '
    b'"A ruling."}]\n'
)


def index(**changes) -> bytes:
    entry = {
        "object": "bulk_data",
        "type": "default_cards",
        "updated_at": UPDATED_AT,
        "download_uri": "https://data.scryfall.io/default-cards/default-cards-20261202100518.json",
        "jsonl_download_uri": FILE_URL,
        **changes,
    }
    rulings = {
        "object": "bulk_data",
        "type": "rulings",
        "updated_at": UPDATED_AT,
        "download_uri": RULINGS_URL,
    }
    return json.dumps(
        {"object": "list", "has_more": False, "data": [entry, rulings]}
    ).encode()


def indexed(body: bytes | None = None) -> Store:
    return Store().keep("bulk-data", body or index())


def fetch(page, name=BULK, url=FILE_URL, store=None):
    site = Site()
    return support.fetch(
        "scryfall", name, page, url, store or indexed(), site=site
    ), site


@pytest.mark.parametrize("case", support.SHARED)
def test_a_bulk_file_comes_to_each_outcome_every_source_shares(case):
    support.shared(
        case, "scryfall", lambda source: feed(source, BULK), WHOLE, indexed()
    )


def test_a_new_bulk_file_is_a_list_stamped_by_the_time_the_index_gives():
    fetched, _site = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == Stamp(UPDATED, "the index's updated_at")
    assert fetched.body == WHOLE


def test_an_index_that_lists_nothing_is_empty():
    fetched, _site = fetch(
        b'{"object": "list", "has_more": false, "data": []}', "bulk-data", INDEX_URL
    )

    assert fetched.outcome is Outcome.EMPTY


@pytest.mark.parametrize(
    ("page", "why"),
    [
        (WHOLE[:-10], "it is cut off before its end"),
        (b'{"id": "a"}\n{"id": "b', "it does not close as JSON"),
        ((200, b'{"id": "a"}', {"Content-Encoding": "gzip"}), "it is not gzip"),
    ],
)
def test_a_bulk_file_that_is_not_whole_is_partial(page, why):
    fetched, _site = fetch(page)

    assert fetched.outcome is Outcome.PARTIAL
    assert why in fetched.detail


def test_a_bulk_file_is_not_asked_for_while_the_store_has_what_the_index_describes():
    kept = build("scryfall", Site(), indexed().keep(BULK, made=UPDATED))
    older = build(
        "scryfall",
        Site(),
        indexed().keep(BULK, made=datetime(2026, 12, 1, 10, tzinfo=UTC)),
    )

    assert not kept.check(feed(kept, BULK)).new
    assert older.check(feed(older, BULK)).new
    assert older.check(feed(older, BULK)).stamp.at == UPDATED


def test_no_bulk_file_is_listed_until_the_index_is_kept_and_then_it_needs_the_index():
    assert [each.name for each in build("scryfall", Site()).feeds()] == [
        "bulk-data",
        "sets",
        "migrations",
        "terms/api",
    ]
    assert feed(build("scryfall", Site(), indexed()), BULK).needs == "bulk-data"


def test_a_link_in_the_index_to_a_host_nobody_named_is_never_asked():
    fetched, site = fetch(
        WHOLE,
        store=indexed(
            index(jsonl_download_uri="https://files.example/default.jsonl.gz")
        ),
    )

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail.startswith("not asked: files.example")
    assert site.asked == []


def test_a_bulk_file_the_index_no_longer_lists_is_not_asked_for_and_says_so():
    fetched, site = fetch(WHOLE, store=indexed(index(type="oracle_cards")))

    assert fetched.outcome is Outcome.PARTIAL
    assert fetched.detail == "not asked: the bulk index lists no default_cards"
    assert site.asked == []


def test_the_index_falls_back_to_the_whole_document_form_when_it_offers_no_lined_form():
    source = build("scryfall", Site(), indexed(index(jsonl_download_uri=None)))

    assert feed(source, BULK).url.endswith(".json")


def sets_page(more: str | None) -> bytes:
    return json.dumps(
        {
            "object": "list",
            "has_more": bool(more),
            "next_page": more,
            "data": [{"code": "abc"}],
        }
    ).encode()


@pytest.mark.parametrize(("listed", "limit"), [("sets", 20), ("migrations", 50)])
def test_further_pages_of_a_paged_list_are_feeds_named_by_the_page_before_up_to_a_limit(
    listed, limit
):
    second = f"https://api.scryfall.com/{listed}?page=2"
    store = Store().keep(listed, sets_page(second)).keep(f"{listed}/2", sets_page(None))
    endless = Store().keep(listed, sets_page(second))
    for number in range(2, 80):
        endless.keep(
            f"{listed}/{number}",
            sets_page(f"https://api.scryfall.com/{listed}?page={number + 1}"),
        )

    paged = build("scryfall", Site(), store)
    names = [
        each.name
        for each in build("scryfall", Site(), endless).feeds()
        if each.name.startswith(f"{listed}/")
    ]

    assert feed(paged, f"{listed}/2").url == second
    assert feed(paged, f"{listed}/2").needs == listed
    assert f"{listed}/3" not in [each.name for each in paged.feeds()]
    assert names[-1] == f"{listed}/{limit}"


def test_the_migrations_and_the_bulk_file_of_rulings_are_feeds_the_build_reads():
    source = build("scryfall", Site(), indexed())

    assert {"migrations", BULK, "bulk/rulings"} <= {
        each.name for each in source.feeds()
    }
    assert feed(source, "bulk/rulings").url == RULINGS_URL
    assert feed(source, "migrations").url == "https://api.scryfall.com/migrations"
    assert fetch(RULINGS, "bulk/rulings", RULINGS_URL)[0].outcome is Outcome.LIST


def test_a_page_of_migrations_is_a_list_of_its_rows():
    page = json.dumps(
        {
            "object": "list",
            "has_more": False,
            "data": [
                {"id": "m", "migration_strategy": "merge", "old_scryfall_id": "a"}
            ],
        }
    ).encode()

    assert (
        fetch(page, "migrations", "https://api.scryfall.com/migrations")[0].outcome
        is Outcome.LIST
    )


def test_a_page_of_sets_is_a_list_and_one_with_none_is_empty():
    url = "https://api.scryfall.com/sets"

    assert fetch(sets_page(None), "sets", url)[0].outcome is Outcome.LIST
    assert (
        fetch(b'{"object": "list", "has_more": false, "data": []}', "sets", url)[
            0
        ].outcome
        is Outcome.EMPTY
    )


def test_a_terms_page_is_kept_as_served_whatever_it_holds():
    fetched, _site = fetch(
        b"<html>API documentation</html>", "terms/api", "https://scryfall.com/docs/api"
    )

    assert fetched.outcome is Outcome.LIST
