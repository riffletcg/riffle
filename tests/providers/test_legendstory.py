import pytest

from riffle import captures
from riffle.captures.collecting import Held
from tests.providers import rules, support
from tests.providers.support import Site, build, defined, feed

RULES = "index/rules"
COMPREHENSIVE = "documents/comprehensive-rules"
PAGES = {
    RULES: rules.page(
        "/documents/FaB-Comprehensive-Rules-v2.4.0.pdf",
        "/documents/FaB-Tournament-Rules-and-Policy-v3.1.pdf",
        "https://fabtcg.com/documents/FaB-Procedure-and-Penalty-Guide-v3.1.pdf",
    )
}


@pytest.mark.parametrize("case", support.SHARED)
def test_the_comprehensive_rules_come_to_each_outcome_every_source_shares(case):
    support.shared(
        case,
        "legendstory",
        lambda each: feed(each, COMPREHENSIVE),
        rules.PDF,
        rules.kept(PAGES),
    )


def test_a_whole_text_file_pdf_or_page_is_a_list_stamped_when_it_was_fetched():
    rules.is_a_list("legendstory", COMPREHENSIVE, RULES, PAGES)


def test_an_empty_file_and_a_page_that_links_to_no_document_are_empty():
    rules.empty("legendstory", COMPREHENSIVE, RULES, rules.kept(PAGES))


def test_a_cut_pdf_a_web_page_for_a_document_and_a_cut_page_are_partial():
    rules.partial("legendstory", COMPREHENSIVE, RULES, rules.kept(PAGES))


def test_each_document_is_where_the_rules_page_links_whatever_the_case_of_its_name():
    listed = {
        each.name: each.url
        for each in build("legendstory", Site(), rules.kept(PAGES)).feeds()
    }

    assert listed == {
        RULES: "https://fabtcg.com/resources/rules-and-policy-center/",
        COMPREHENSIVE: "https://fabtcg.com/documents/FaB-Comprehensive-Rules-v2.4.0.pdf",
        "documents/tournament-rules": "https://fabtcg.com/documents/FaB-Tournament-Rules-and-Policy-v3.1.pdf",
        "documents/penalty-guide": "https://fabtcg.com/documents/FaB-Procedure-and-Penalty-Guide-v3.1.pdf",
        "terms/licensed-assets": "https://fabtcg.com/resources/terms-use-licensed-assets/",
        "terms/conditions": "https://legendstory.com/terms-conditions/",
    }


def test_a_document_its_page_no_longer_links_to_is_not_asked_for_and_says_so():
    rules.unlinked("legendstory", COMPREHENSIVE, RULES, PAGES)


def test_the_source_is_held_so_no_collector_asks_it(tmp_path):
    with pytest.raises(Held, match="legendstory is held"):
        captures.collect(defined("legendstory"), root=tmp_path, client=object())

    assert not (tmp_path / "captures").exists()
