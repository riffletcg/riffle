import pytest

from riffle import captures
from riffle.captures.collecting import Held
from tests.providers import documents, support
from tests.providers.support import Site, build, defined, feed

UNITS = "units"
WHOLE = b'[{"title": "Stormtroopers", "faction": "empire", "rank": "corps"}]'


@pytest.mark.parametrize("case", support.SHARED)
def test_a_units_file_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "legion", lambda source: feed(source, UNITS), WHOLE)


def test_a_whole_units_file_is_a_list_stamped_when_it_was_fetched():
    documents.is_a_list("legion", UNITS, WHOLE)


def test_a_units_file_with_no_units_is_empty():
    documents.empty("legion", UNITS)


def test_a_units_file_that_is_not_a_whole_list_is_partial():
    documents.partial("legion", UNITS, WHOLE)


def test_the_feeds_are_units_upgrades_points_and_kits_at_a_host_that_never_answers():
    source = build("legion", Site())

    assert [listed.name for listed in source.feeds()] == [
        "units",
        "upgrades",
        "points",
        "kits",
    ]
    assert defined("legion").hosts == ("legion.invalid",)


def test_the_source_is_held_so_no_collector_asks_it(tmp_path):
    with pytest.raises(Held, match="legion is held"):
        captures.collect(defined("legion"), root=tmp_path, client=object())
