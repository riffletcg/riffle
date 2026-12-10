"""Valuing lots at the newest day's lowest sell price, in one currency, unconverted."""

from datetime import UTC, date, datetime
from decimal import Decimal

from riffle.collection import Holding, value

ADDED = datetime(2026, 12, 1, tzinfo=UTC)


def lot(product_id: str | None, qty: int, finish: str = "nonfoil") -> Holding:
    return Holding(
        f"lot {product_id}",
        product_id,
        finish,
        "en",
        "near_mint",
        None,
        None,
        qty,
        ADDED,
    )


def price(product_id: str, day: int, amount: str, **more) -> dict:
    return {
        "product_id": product_id,
        "finish": "nonfoil",
        "date": date(2026, 12, day),
        "kind": "sell",
        "currency": "USD",
        "price": Decimal(amount),
    } | more


def test_a_lot_is_worth_its_copies_at_the_lowest_sell_price_of_the_newest_day():
    prices = [
        price("bolt", 1, "0.90"),
        price("bolt", 2, "1.30"),
        price("bolt", 2, "1.20"),
    ]

    valued = value([lot("bolt", 3)], prices)

    (only,) = valued.lots
    assert (only.unit, only.worth, valued.total) == (
        Decimal("1.20"),
        Decimal("3.60"),
        Decimal("3.60"),
    )


def test_a_buy_price_another_currency_and_another_finish_are_not_read():
    prices = [
        price("bolt", 2, "0.10", kind="buy"),
        price("bolt", 2, "0.20", currency="EUR"),
        price("bolt", 2, "0.30", finish="foil"),
    ]

    valued = value([lot("bolt", 1)], prices)

    assert valued.unpriced == (lot("bolt", 1),)
    assert valued.total == 0


def test_a_lot_the_catalog_does_not_know_has_no_price():
    valued = value([lot(None, 2), lot("bolt", 1)], [price("bolt", 1, "1.00")], "USD")

    assert [each.product_id for each in valued.unpriced] == [None]
    assert (valued.currency, valued.total) == ("USD", Decimal("1.00"))
