import json

import pytest

from riffle.sources import Outcome
from riffle.sources.consented import TOKEN
from riffle.sources.contract import Pages
from riffle.sources.http import WITHHELD
from tests.providers import support
from tests.providers.support import Site, Store, build, feed

LISTS = "https://api.riffle.gg/v1/lists/consented?page_size=100"
PLAY = "https://api.riffle.gg/v1/play/consented?page_size=100"
ROW = {
    "kind": "match_result",
    "schema_version": "1.0.0",
    "text_version": "2026-12",
    "contributor": "c" * 64,
    "fields": {
        "game_id": "mtg",
        "kind": "match",
        "seats": 2,
        "result": "win",
        "games_won": 2,
        "games_lost": 1,
    },
    "shared_at": "2026-12-01T18:00:00Z",
}


def page(rows: list[dict], token: str | None = None) -> bytes:
    """Return a page of a feed as the service serves it."""
    served = {"items": rows} | ({"next_page_token": token} if token else {})
    return json.dumps(served).encode()


WHOLE = page([ROW])


@pytest.fixture(autouse=True)
def token(monkeypatch):
    monkeypatch.setenv(TOKEN, "rff-secret")


def fetch(body, name="play"):
    return support.fetch("consented", name, body)


@pytest.mark.parametrize("case", support.SHARED)
def test_a_page_of_shared_rows_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "consented", lambda source: feed(source, "play"), WHOLE)


def test_each_area_s_feed_is_asked_at_its_own_address_a_full_page_at_a_time():
    source = build("consented", Site())

    assert [(each.name, each.url) for each in source.feeds()] == [
        ("lists", LISTS),
        ("play", PLAY),
    ]


def test_a_page_of_shared_rows_is_a_list_and_so_is_an_empty_one():
    """A reading with no rows says no one shares anything now, as the build must see."""
    assert fetch(WHOLE).outcome is Outcome.LIST
    assert fetch(page([])).outcome is Outcome.LIST


def test_a_page_that_is_not_json_or_has_no_items_is_partial():
    assert fetch(WHOLE[:20]).outcome is Outcome.PARTIAL
    assert fetch(b'{"rows": []}').outcome is Outcome.PARTIAL


def test_a_page_is_asked_with_the_platform_s_token_which_no_record_holds():
    site = Site({PLAY: WHOLE})
    source = build("consented", site)

    fetched = source.fetch(feed(source, "play"))

    assert site.asked[0].headers["Authorization"] == "Bearer rff-secret"
    assert ("Authorization", WITHHELD) in fetched.request.headers
    assert "rff-secret" not in json.dumps(fetched.request.headers)


def test_without_a_token_nothing_is_asked_and_the_attempt_says_why(monkeypatch):
    monkeypatch.delenv(TOKEN)
    site = Site({PLAY: WHOLE})
    source = build("consented", site)

    fetched = source.fetch(feed(source, "play"))

    assert fetched.outcome is Outcome.PARTIAL
    assert TOKEN in fetched.detail
    assert site.urls == []


def test_each_further_page_is_the_first_s_address_with_the_token_the_page_before_gave():
    store = Store().keep("play", page([ROW], "abc")).keep("play/2", page([ROW], "d-e"))

    source = build("consented", Site(), store)

    assert feed(source, "play/2").url == f"{PLAY}&page_token=abc"
    assert feed(source, "play/2").needs == "play"
    assert feed(source, "play/3").url == f"{PLAY}&page_token=d-e"
    assert "play/4" not in [each.name for each in source.feeds()]
    assert "lists/2" not in [each.name for each in source.feeds()]


def test_a_reading_names_each_feed_s_pages_and_whether_the_last_ends_it():
    store = Store().keep("lists", page([ROW], "abc")).keep("lists/2", page([]))
    store.keep("play", page([ROW], "abc"))

    readings = build("consented", Site(), store).readings()

    assert readings == [
        Pages(("lists", "lists/2"), ends=True),
        Pages(("play", "play/2"), ends=False),
    ]


def test_the_feed_is_held_and_kept_privately_until_a_collector_holds_the_token():
    described = support.defined("consented")

    assert TOKEN in described.held
    assert described.store == "captures-private"
    assert described.option("lists_pages_max") == described.option("play_pages_max")
