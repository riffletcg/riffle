"""The feeds each source's table gives the second capture.

Every rule names feeds its provider lists.
"""

import json
from fnmatch import fnmatchcase

import pytest

from riffle import curation
from riffle.captures import second
from tests.providers import test_scryfall, test_tcgcsv
from tests.providers.support import Site, Store, build

SOURCES = curation.sources()
COVERED = sorted(name for name, table in SOURCES.items() if table.get("second_capture"))
# What a provider must have kept before it lists the feeds a rule names: an index, a
# list of sets.
KEPT = {
    "scryfall": test_scryfall.indexed().keep(
        "sets",
        json.dumps(
            {"has_more": True, "next_page": "https://api.scryfall.com/sets?page=2"}
        ).encode(),
    ),
    "tcgcsv": test_tcgcsv.catalogue(),
}


def test_the_sources_whose_publishes_cannot_be_asked_again_are_the_ones_covered():
    assert COVERED == [
        "cardkingdom",
        "cardmarket",
        "manapool",
        "mtgjson",
        "scryfall",
        "tcgcsv",
    ]


@pytest.mark.parametrize("name", COVERED)
def test_every_rule_of_a_source_names_a_feed_its_provider_lists(name):
    rules = second.covers(SOURCES[name]["second_capture"])
    listed = [
        feed.name for feed in build(name, Site(), KEPT.get(name, Store())).feeds()
    ]

    for rule in rules:
        assert [each for each in listed if fnmatchcase(each, rule.feed)], (
            f"{rule.feed} matches no feed"
        )


@pytest.mark.parametrize("name", COVERED)
def test_a_rule_finds_its_address_through_a_feed_the_source_has(name):
    found = build(name, Site(), KEPT.get(name, Store())).feeds()

    for rule in second.covers(SOURCES[name]["second_capture"]):
        if rule.via is not None:
            assert rule.via.feed in {feed.name for feed in found}


def test_mtgjson_s_ninety_day_and_day_s_prices_are_left_to_be_asked_again():
    rules = second.covers(SOURCES["mtgjson"]["second_capture"])

    for priced in ("AllPrices.json.xz", "AllPricesToday.json.xz"):
        assert not [rule for rule in rules if fnmatchcase(priced, rule.feed)]
