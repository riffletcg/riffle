"""A list written for another app: sections in its order, owned printings pinned, and Magic Online's names."""

import pytest
import riffle_core

from riffle import lists
from riffle.lists import Card, Line, Release


def line(section: str, count: int, name: str, layout: str = "normal", product_id: str | None = None) -> Line:
    item_id = name.lower()
    return Line(section, count, name, item_id, product_id, Card(item_id, name, {}, {"layout": layout}))


DECK = [
    line("commander", 1, "Krenko, Mob Boss"),
    line("main", 1, "Sol Ring"),
    line("main", 1, "Fire // Ice", "split"),
    line("main", 1, "Delver of Secrets // Insectile Aberration", "transform", "delver-isd"),
    line("sideboard", 2, "Lightning Bolt"),
]
RELEASE = Release("mtg", "b1", (), (riffle_core.ProductRow("delver-isd", "delver", "isd", "51", []),), {})


def test_moxfield_has_its_sections_and_pins_only_an_owned_printing_or_one_the_list_named():
    written = lists.write(DECK, "moxfield", release=RELEASE, pins={"sol ring": ("c21", "263")})

    assert written == (
        "Commander\n1 Krenko, Mob Boss\n\n"
        "Deck\n1 Sol Ring (C21) 263\n1 Fire // Ice\n1 Delver of Secrets // Insectile Aberration (ISD) 51\n\n"
        "Sideboard\n2 Lightning Bolt\n"
    )


def test_magic_online_takes_the_commander_in_the_sideboard_and_names_split_cards_its_own_way():
    assert lists.write(DECK, "mtgo") == (
        "1 Sol Ring\n1 Fire/Ice\n1 Delver of Secrets\n\n1 Krenko, Mob Boss\n2 Lightning Bolt\n"
    )


def test_manabox_is_a_line_a_card_and_arena_names_alone():
    pins = {"sol ring": ("c21", "263")}

    assert lists.write(DECK[:2], "manabox", pins=pins) == "1 Krenko, Mob Boss\n1 Sol Ring (C21) 263\n"
    assert lists.write(DECK[:2], "arena", pins=pins) == "Commander\n1 Krenko, Mob Boss\n\nDeck\n1 Sol Ring\n"


def test_a_store_s_mass_entry_lists_only_what_is_still_to_buy():
    assert lists.write(DECK, "tcgplayer", missing={"Sol Ring": 1, "Lightning Bolt": 0}) == "1 Sol Ring\n"


def test_an_unknown_form_names_the_forms_there_are():
    with pytest.raises(ValueError, match="no form 'cockatrice'; the forms are moxfield"):
        lists.write(DECK, "cockatrice")
