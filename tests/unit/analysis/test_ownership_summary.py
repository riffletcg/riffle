"""Ownership: each card of a list owned, partly owned, missing, or no card at all."""

from collections import Counter
from datetime import UTC, datetime

from riffle.analysis import ownership_summary as ownership
from riffle.collection import Holding
from riffle.lists import Card, Kept, Line
from tests.unit.analysis.making import note, perform, table


def card(name: str, kind: str = "Instant") -> Card:
    return Card(name, name, {"type": kind})


def kept(*lines: tuple[int, Card | str], format: str | None = "modern") -> Kept:
    return Kept(
        "list",
        "list",
        "mtg",
        format,
        tuple(
            Line("main", n, each.name, each.item_id, None, each)
            if isinstance(each, Card)
            else Line("main", n, each, None, None, None)
            for n, each in lines
        ),
    )


def lot(product_id: str | None, qty: int, note: str | None = None) -> Holding:
    return Holding(
        product_id or note or "",
        product_id,
        "nonfoil",
        "en",
        None,
        None,
        note,
        qty,
        datetime.now(UTC),
    )


def test_a_plain_basic_is_always_owned_and_a_snow_covered_one_is_not():
    plain, snow = (
        card("Mountain", "Basic Land — Mountain"),
        card("Snow-Covered Mountain", "Basic Snow Land — Mountain"),
    )
    found = {
        need.name: need for need in ownership.needs(kept((20, plain), (4, snow)), {})
    }
    assert found["Mountain"].status == ownership.OWNED and found["Mountain"].short == 0
    assert (
        found["Snow-Covered Mountain"].status == ownership.MISSING
        and found["Snow-Covered Mountain"].short == 4
    )


def test_a_card_held_short_is_partly_owned_and_one_held_beyond_the_need_is_owned():
    bolt, ring, fire = card("Bolt"), card("Ring"), card("Fire")
    copies = {"Bolt": Counter({"a": 3}), "Ring": Counter({"b": 1, "c": 1})}
    found = {
        need.name: need
        for need in ownership.needs(kept((4, bolt), (1, ring), (1, fire)), copies)
    }
    assert (found["Bolt"].status, found["Bolt"].short) == (ownership.PARTLY, 1)
    assert (found["Ring"].status, found["Ring"].short) == (ownership.OWNED, 0)
    assert (found["Fire"].status, found["Fire"].short) == (ownership.MISSING, 1)


def test_a_lot_counts_toward_a_card_by_its_printing_and_never_by_its_name():
    copies, loose = ownership.held(
        [lot("printing", 3), lot(None, 2, note="Bolt"), lot("unknown", 1)],
        {"printing": "Bolt"},
    )
    assert copies == {"Bolt": Counter({"printing": 3})}
    assert [each.qty for each in loose] == [2, 1]


def test_a_name_that_matches_no_card_is_reported_and_not_dropped():
    (need,) = ownership.needs(kept((2, "Nonsense Card")), {})
    assert (need.status, need.short) == (ownership.NO_CARD, 2)


def test_an_arena_list_counts_wildcards_by_each_card_s_cheapest_arena_rarity():
    bolt, ring, fire, plain = (
        card("Bolt"),
        card("Ring"),
        card("Fire"),
        card("Plains", "Basic Land — Plains"),
    )
    rarity = ownership.rarities(
        [
            {"product_id": "b1", "item_id": "Bolt", "rarity": "rare"},
            {"product_id": "b2", "item_id": "Bolt", "rarity": "common"},
            {"product_id": "r1", "item_id": "Ring", "rarity": "mythic"},
            {"product_id": "f1", "item_id": "Fire", "rarity": "uncommon"},
        ],
        [
            {"product_id": "b1", "markets": ["arena"]},
            {"product_id": "b2", "markets": ["paper", "arena"]},
            {"product_id": "r1", "markets": ["arena"]},
            {"product_id": "f1", "markets": ["paper"]},
        ],
    )
    needs = ownership.needs(kept((4, bolt), (6, ring), (1, fire), (20, plain)), {})
    assert ownership.wildcards(needs, rarity) == Counter(
        {"common": 4, "mythic": 4, ownership.NOT_ON_ARENA: 1}
    )


def test_the_run_lists_what_to_get_for_each_list_against_the_collection(tmp_path):
    note(
        tmp_path / "lists",
        "burn",
        "5 Lightning Bolt\n1 Sol Ring\n2 Fire // Ice\n1 Nonsense Card",
        format="modern",
    )
    done = perform("ownership", tmp_path / "lists", tmp_path / "out")
    cards = {row["card"]: row for row in table(done, "cards")}
    assert (cards["Lightning Bolt"]["status"], cards["Lightning Bolt"]["to get"]) == (
        "partly owned",
        "1",
    )
    assert (
        cards["Sol Ring"]["status"] == "owned"
        and cards["Fire // Ice"]["status"] == "missing"
    )
    assert cards["Nonsense Card"]["status"] == "no card"
    (row,) = table(done, "lists")
    assert (
        row["owned"],
        row["partly owned"],
        row["missing"],
        row["no card"],
        row["copies to get"],
    ) == (
        "1",
        "1",
        "1",
        "1",
        "4",
    )
