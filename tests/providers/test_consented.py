import json

import pytest

from riffle.sources import Outcome
from tests.providers import support
from tests.providers.support import feed

URL = "https://api.riffle.gg/v1/consented/games"
WHOLE = json.dumps(
    {"rows": [{"row_id": "r1", "contributor": "c1", "won": True}]}
).encode()


def fetch(page):
    return support.fetch("consented", "games", page)


@pytest.mark.parametrize("case", support.SHARED)
def test_a_page_of_shared_rows_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "consented", lambda source: feed(source, "games"), WHOLE)


def test_a_page_of_shared_rows_is_a_list_and_so_is_an_empty_one():
    """A reading with no rows says no one shares anything now, as the build must see."""
    assert fetch(WHOLE).outcome is Outcome.LIST
    assert fetch(b'{"rows": []}').outcome is Outcome.LIST


def test_the_feed_is_held_and_kept_privately_until_the_service_serves_it():
    described = support.defined("consented")

    assert described.held
    assert described.store == "captures-private"


def test_a_page_that_is_not_json_is_partial():
    fetched = fetch(b'{"rows": [{"row_id": "r1"')

    assert fetched.outcome is Outcome.PARTIAL
