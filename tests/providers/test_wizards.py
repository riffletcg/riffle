import pytest

from riffle import captures
from riffle.captures.collecting import Held
from tests.providers import rules, support
from tests.providers.support import Site, build, defined, feed

RULES, TOURNAMENT = "index/rules", "index/tournament"
COMPREHENSIVE = "documents/comprehensive-rules"
TEXT_FILE = "https://media.wizards.com/2026/downloads/MagicCompRules%2020261114.txt"
PAGES = {
    RULES: rules.page("/en/news", TEXT_FILE),
    TOURNAMENT: rules.page(
        "/ContentResources/WPN/MTG_MTR_2026_Nov18_EN.pdf",
        "/ContentResources/WPN/MTG_IPG_2026_Nov18_EN.pdf",
    ),
}


@pytest.mark.parametrize("case", support.SHARED)
def test_the_comprehensive_rules_come_to_each_outcome_every_source_shares(case):
    support.shared(
        case,
        "wizards",
        lambda source: feed(source, COMPREHENSIVE),
        rules.TEXT,
        rules.kept(PAGES),
    )


def test_a_whole_text_file_pdf_or_page_is_a_list_stamped_when_it_was_fetched():
    rules.is_a_list("wizards", COMPREHENSIVE, RULES, PAGES)


def test_an_empty_file_and_a_page_that_links_to_no_document_are_empty():
    rules.empty("wizards", COMPREHENSIVE, RULES, rules.kept(PAGES))


def test_a_cut_pdf_a_web_page_for_a_document_and_a_cut_page_are_partial():
    rules.partial("wizards", COMPREHENSIVE, RULES, rules.kept(PAGES))


def test_no_document_is_listed_before_its_page_is_kept_then_each_is_where_it_links():
    assert [each.name for each in build("wizards", Site()).feeds()] == [
        RULES,
        TOURNAMENT,
        "terms/fan-content-policy",
        "terms/general",
    ]

    listed = {
        each.name: each for each in build("wizards", Site(), rules.kept(PAGES)).feeds()
    }

    assert listed[COMPREHENSIVE].url == TEXT_FILE
    assert listed[COMPREHENSIVE].needs == RULES
    assert listed["documents/tournament-rules"].url == (
        "https://wpn.wizards.com/ContentResources/WPN/MTG_MTR_2026_Nov18_EN.pdf"
    )
    assert listed["documents/penalty-guide"].url.endswith("MTG_IPG_2026_Nov18_EN.pdf")


def test_a_document_its_page_no_longer_links_to_is_not_asked_for_and_says_so():
    rules.unlinked("wizards", COMPREHENSIVE, RULES, PAGES)


def test_the_source_is_held_so_no_collector_asks_it(tmp_path):
    with pytest.raises(Held, match="wizards is held"):
        captures.collect(defined("wizards"), root=tmp_path, client=object())

    assert not (tmp_path / "captures").exists()
