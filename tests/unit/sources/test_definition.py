from datetime import timedelta

import pytest

from riffle import curation
from riffle.sources import PROVIDERS, definition
from riffle.sources.definition import BadDefinition

TABLE = {
    "name": "example",
    "store": "captures",
    "hosts": ["example.test"],
    "pace": {
        "requests": 5,
        "window_seconds": 900,
        "gap_seconds": 5,
        "pause_seconds": [3600, 7200],
        "levels": 5,
    },
    "budget": {"requests_a_day": 9000, "order": ["prices", "products"]},
    "feeds": [
        {
            "name": "list",
            "url": "https://example.test/list",
            "max_bytes": 1000,
            "absent": [403, 404],
        }
    ],
    "terms": [{"name": "terms/api", "url": "https://example.test/terms"}],
    "options": {"zone": "UTC"},
}


def test_a_definition_is_read_from_its_table():
    read = definition.read(TABLE)

    assert read.limits.window == timedelta(minutes=15)
    assert read.limits.gap == timedelta(seconds=5)
    assert read.limits.pauses == (timedelta(hours=1), timedelta(hours=2))
    assert read.limits.daily == 9000
    assert read.limits.order == ("prices", "products")
    assert read.limits.levels == 5
    assert read.feed("list").absent == (403, 404)
    assert read.terms[0].max_bytes == 8 << 20
    assert read.option("zone") == "UTC"


@pytest.mark.parametrize("key", ["name", "store", "hosts", "pace"])
def test_a_definition_that_lacks_a_required_key_is_refused_and_names_it(key):
    with pytest.raises(BadDefinition, match=key):
        definition.read({k: v for k, v in TABLE.items() if k != key})


def test_a_definition_for_an_unknown_store_and_a_feed_with_no_size_limit_are_refused():
    with pytest.raises(BadDefinition, match="store"):
        definition.read({**TABLE, "store": "somewhere"})
    with pytest.raises(BadDefinition, match="max_bytes"):
        definition.read(
            {**TABLE, "feeds": [{"name": "list", "url": "https://example.test/list"}]}
        )


def test_asking_a_definition_for_a_feed_or_option_it_lacks_says_which():
    read = definition.read(TABLE)

    with pytest.raises(BadDefinition, match="'prices'"):
        read.feed("prices")
    with pytest.raises(BadDefinition, match="'base'"):
        read.option("base")


def test_every_source_with_a_definition_has_a_provider_and_each_provider_one():
    assert sorted(curation.sources()) == sorted(PROVIDERS)
