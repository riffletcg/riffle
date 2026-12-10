import pytest

from riffle import captures
from riffle.captures.collecting import Held
from tests.providers import documents, support
from tests.providers.support import Site, build, defined, feed

CARDS = "card/english"
WHOLE = b'[{"unique_id": "c1", "name": "Sink Below", "pitch": "1", "printings": []}]'


@pytest.mark.parametrize("case", support.SHARED)
def test_a_card_file_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "fabcube", lambda source: feed(source, CARDS), WHOLE)


def test_a_whole_card_file_is_a_list_stamped_when_it_was_fetched():
    documents.is_a_list("fabcube", CARDS, WHOLE)


def test_a_card_file_with_no_cards_is_empty():
    documents.empty("fabcube", CARDS)


def test_a_card_file_that_is_not_a_whole_list_is_partial():
    documents.partial("fabcube", CARDS, WHOLE)


def test_the_feeds_are_the_english_cards_and_sets_and_the_terms_last():
    source = build("fabcube", Site())

    assert [listed.name for listed in source.feeds()] == [
        "card/english",
        "set/english",
        "terms/readme",
    ]


def test_the_source_is_held_so_no_collector_asks_it(tmp_path):
    with pytest.raises(Held, match="fabcube is held"):
        captures.collect(defined("fabcube"), root=tmp_path, client=object())

    assert not (tmp_path / "captures").exists()
