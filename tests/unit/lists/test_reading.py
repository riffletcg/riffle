"""A list read, matched against a build's release, and checked against a format.

Each step goes through the core.
"""

import pytest
import riffle_core

from riffle import lists
from tests.build.support import owned

BURN = (
    "4 Lightning Bolt\n2 Sol Ring\n20 Mountain\n1 Nothing Like It\n\n2 Lightning Bolt\n"
)


@pytest.fixture(scope="module")
def release() -> lists.Release:
    root, _made = owned()
    return lists.release("mtg", root=root)


def resolved(release: lists.Release, text: str = BURN):
    return lists.resolve(lists.parse(text, "mtg"), release)


def test_a_line_is_matched_by_name_and_a_name_nothing_goes_by_is_reported_not_dropped(
    release,
):
    found = resolved(release)

    assert [each.item_id is not None for each in found.entries] == [
        True,
        True,
        False,
        False,
        True,
    ]
    assert lists.describe(found.problems) == [
        "Nothing is named “Mountain”.",
        "Nothing is named “Nothing Like It”.",
    ]


def test_only_a_card_a_deck_may_hold_is_matched_not_a_token_or_art_card_of_that_name(
    release,
):
    # The release holds an art card whose faces are both named Lightning Bolt.
    assert (
        sum(card.name.startswith("Lightning Bolt") for card in release.cards.values())
        == 2
    )

    (bolt,) = resolved(release, "1 Lightning Bolt").entries

    assert release.name(bolt.item_id) == "Lightning Bolt"


def test_a_list_is_checked_against_a_format_by_name_or_alias_with_errors_from_the_core(
    release,
):
    by_name = lists.check(resolved(release), "Modern", release)
    by_alias = lists.check(resolved(release), "EDH", release)

    said = lists.describe(by_name.problems)
    assert (by_name.format, by_name.verdict) == ("modern", riffle_core.Verdict.NotLegal)
    assert "“Sol Ring” is not legal in modern (paper)." in said
    # The sideboard's copies count toward the limit of four.
    assert "The list has 6 copies of “Lightning Bolt”, and the format allows 4." in said
    assert by_alias.format == "commander"


def test_a_format_the_game_lacks_is_refused_naming_the_ones_it_has(release):
    with pytest.raises(
        lists.UnknownFormat, match=r"mtg has no format 'nonesuch'; it has .*modern"
    ):
        lists.check(resolved(release), "nonesuch", release)


def test_a_restricted_card_is_judged_by_the_catalog_s_status(release):
    said = lists.describe(lists.check(resolved(release), "vintage", release).problems)

    assert "“Sol Ring” is restricted to one copy, and the list has 2." in said


def test_each_line_carries_its_card_with_what_the_catalog_holds_past_the_search_fields(
    release,
):
    lines = lists.lines(
        resolved(release, "Deck\n2 Sol Ring\n\nSideboard\n1 Fire // Ice"), release
    )

    ring, split = lines
    assert (ring.top, ring.count, ring.name) == ("main", 2, "Sol Ring")
    assert ring.card is not None and ring.card.extra["produced_mana"] == ["C"]
    assert (
        split.card is not None
        and split.card.extra["layout"] == "split"
        and split.top == "sideboard"
    )


def test_the_owner_s_lists_are_read_from_the_private_dataset_at_their_newest_version():
    root, _made = owned()

    (burn,) = lists.owned(root=root)

    assert (burn.name, burn.game, burn.format) == ("decks/burn", "mtg", None)
    assert [(line.top, line.count, line.name) for line in burn.lines] == [
        ("main", 4, "Lightning Bolt"),
        ("main", 1, "Sol Ring"),
        ("main", 1, "Fire // Ice"),
        ("sideboard", 2, "Fire // Ice"),
    ]


def test_a_public_list_carries_its_event_s_format_and_its_place():
    root, _made = owned()

    found = lists.published(root=root)

    assert found and all(each.format and each.event_id for each in found)
    assert (found[0].format, found[0].name) == ("modern", "Modern Challenge 32, 1")


def test_a_problem_is_given_the_core_s_words_or_else_its_code():
    found = [
        riffle_core.Problem(code, riffle_core.Severity.Error, "", {"name": "Mountain"})
        for code in ("list.name_unknown", "made.up")
    ]

    assert lists.describe(found) == ["Nothing is named “Mountain”.", "made.up"]
