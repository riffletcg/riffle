"""Pricing: a card at its cheapest playable printing, and a list two ways.

A list is priced as paper to buy and as the whole list online.
"""

from datetime import date
from decimal import Decimal

from riffle.analysis import pricing_summary as pricing
from riffle.analysis.ownership_summary import Need
from tests.unit.analysis.making import note, perform, table


def price(
    day: int, product: str, finish: str, amount: str, currency: str = "USD"
) -> dict[str, object]:
    return {
        "date": date(2026, 12, day),
        "product_id": product,
        "finish": finish,
        "currency": currency,
        "kind": "sell",
        "price": Decimal(amount),
    }


def test_a_card_costs_its_cheapest_playable_printing_s_newest_sell_price_or_unknown():
    offered = pricing.offered(
        [
            {"product_id": "new", "item_id": "bolt", "finishes": ["nonfoil"]},
            {"product_id": "foil", "item_id": "bolt", "finishes": ["foil"]},
            {"product_id": "gold", "item_id": "bolt", "finishes": ["nonfoil"]},
            {"product_id": "ring", "item_id": "ring", "finishes": ["nonfoil"]},
        ],
        [{"product_id": "gold", "playable": False}],
        [
            {"product_id": each, "markets": ["paper"]}
            for each in ("new", "foil", "gold", "ring")
        ],
    )
    rows = [
        price(1, "new", "nonfoil", "3.00"),
        price(2, "new", "nonfoil", "2.00"),
        price(1, "foil", "foil", "1.00"),
        price(2, "foil", "foil", "2.50"),
        price(2, "gold", "nonfoil", "0.10"),
        price(2, "new", "nonfoil", "0.01", "EUR"),
    ]
    assert pricing.prices(offered[pricing.PAPER], rows, "USD") == {
        "bolt": Decimal("2.00")
    }


def test_paper_counts_the_copies_still_to_buy_and_online_the_whole_list():
    needs = [
        Need("Bolt", "bolt", 4, 3),
        Need("Ring", "ring", 1, 1),
        Need("Mountain", "mountain", 20, 0, basic=True),
        Need("Nonsense", None, 2, 0),
    ]
    paper = pricing.total(
        needs, {"bolt": Decimal(2), "ring": Decimal(90)}, online=False
    )
    assert (paper.known, paper.unpriced, paper.value) == (
        Decimal(2),
        ("Nonsense",),
        None,
    )
    whole = pricing.total(
        needs[:3], {"bolt": Decimal("0.5"), "ring": Decimal(3)}, online=True
    )
    assert (whole.known, whole.unpriced, whole.value) == (Decimal(5), (), Decimal(5))


def test_a_card_s_price_history_is_a_line_a_day_at_its_cheapest_playable_printing():
    offers = [("new", "nonfoil"), ("old", "nonfoil")]
    rows = [
        price(1, "new", "nonfoil", "3"),
        price(1, "old", "nonfoil", "2"),
        price(2, "new", "nonfoil", "1"),
    ]
    assert pricing.history(offers, rows, "USD") == [
        (date(2026, 12, 1), Decimal(2)),
        (date(2026, 12, 2), Decimal(1)),
    ]


def test_the_run_prices_each_list_and_draws_the_history_of_the_cards_named(tmp_path):
    note(tmp_path / "lists", "burn", "5 Lightning Bolt\n1 Sol Ring", format="modern")
    done = perform(
        "pricing",
        tmp_path / "lists",
        tmp_path / "out",
        {"cards": "Lightning Bolt; Sol Ring"},
    )
    (row,) = table(done, "lists")
    assert float(row["paper to buy"]) > 0
    # Sol Ring is sold on no Magic Online printing, so the whole list online is unknown,
    # not cheaper.
    assert (row["online whole list"], row["online unpriced"]) == (
        "",
        "Sol Ring",
    ) and float(row["online priced part"]) > 0
    days = [
        each["date"]
        for each in table(done, "history")
        if each["card"] == "Lightning Bolt"
    ]
    assert days == sorted(set(days)) and len(days) >= 1
    assert (done.folder / "charts" / "history.svg").is_file()
