"""Pricing: what each list costs in paper still to buy, and whole on Magic Online.

A card's price in a market is the newest sell price of its cheapest playable printing
sold there. Each printing and finish is priced as the collection values a lot: at its
lowest sell price on the newest day it has one. The card takes the lowest of those among
its printings that some format allows and that the market sells. A card with no such
price has none: it is unknown, never zero, and a total over it is unknown too, with the
part that is known beside it.

Paper is priced in the currency asked for and counts only the copies still to buy, as
the ownership analysis counts them against the collection. Magic Online is priced in
event tickets and counts the whole list, since a digital collection holds none of the
paper cards. A plain basic land costs nothing in either.

A card's price history is a line a day: on each day, the lowest sell price of its
playable printings in the market of the currency asked for.
"""

from collections import defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from datetime import date
from decimal import Decimal
from typing import Any

import riffle.collection as collection
from riffle.analysis import charts, running
from riffle.analysis.charts import Chart, Series
from riffle.analysis.ownership_summary import Need, collected, needs
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context, Parameter

PAPER, ONLINE, TICKETS = "paper", "mtgo", "TIX"
SELL = "sell"
SEPARATOR = ";"
"""What parts the names of the cards asked for: a card's name may hold a comma."""

type Offers = Mapping[str, Sequence[tuple[str, str]]]
"""Each card's printings and finishes a market sells, by card."""


@dataclass(frozen=True)
class Total:
    """A list's price in one market: the part known, and the cards with no price."""

    known: Decimal
    unpriced: tuple[str, ...]

    @property
    def value(self) -> Decimal | None:
        """Return the whole price; None when a card has none."""
        return None if self.unpriced else self.known


def offered(
    printings: Iterable[Mapping[str, Any]],
    magic: Iterable[Mapping[str, Any]],
    products: Iterable[Mapping[str, Any]],
) -> dict[str, dict[str, list[tuple[str, str]]]]:
    """Return the playable printings and finishes of each card, by market and card.

    Args:
        printings: Rows of the catalog's ``printings``.
        magic: Rows of the catalog's ``mtg_printings``, which say whether a Magic
            printing is playable; a printing of another game has none and counts as
            playable.
        products: Rows of the catalog's ``products``, which say where each is sold.
    """
    unplayable = {row["product_id"] for row in magic if not row["playable"]}
    markets = {row["product_id"]: row["markets"] or () for row in products}
    found: dict[str, dict[str, list[tuple[str, str]]]] = defaultdict(
        lambda: defaultdict(list)
    )
    for row in printings:
        if row["product_id"] not in unplayable:
            for market in markets.get(row["product_id"], ()):
                found[market][row["item_id"]] += [
                    (row["product_id"], each) for each in row["finishes"] or ()
                ]
    return found


def prices(
    offers: Offers, rows: Iterable[Mapping[str, Any]], currency: str
) -> dict[str, Decimal]:
    """Return each card's price in a currency, by card; a card with none is left out.

    Args:
        offers: Each card's printings and finishes in the market.
        rows: Rows of the market's ``prices``.
        currency: The currency.
    """
    return collection.cheapest(collection.newest(rows, currency), offers)


def total(
    needed: Sequence[Need], priced: Mapping[str, Decimal], *, online: bool
) -> Total:
    """Price a list in a market: online every copy; in paper the copies still to buy."""
    known, unpriced = Decimal(0), []
    for need in needed:
        copies = need.needed if online else need.short
        if copies and not need.basic:
            price = priced.get(need.item_id or "")
            if price is None:
                unpriced.append(need.name)
            else:
                known += price * copies
    return Total(known, tuple(unpriced))


def history(
    offers: Sequence[tuple[str, str]], rows: Iterable[Mapping[str, Any]], currency: str
) -> list[tuple[date, Decimal]]:
    """Return a card's price on each day it has one.

    A day's price is the lowest sell price of its printings that day.
    """
    wanted = set(offers)
    days: dict[date, Decimal] = {}
    for row in rows:
        if (
            row["kind"] == SELL
            and row["currency"] == currency
            and row["price"] is not None
            and (row["product_id"], row["finish"]) in wanted
        ):
            held = days.get(row["date"])
            days[row["date"]] = (
                row["price"] if held is None else min(held, row["price"])
            )
    return sorted(days.items())


def _amount(value: Decimal | None) -> float | None:
    return None if value is None else float(value)


def _history(
    context: Context,
    offers: Mapping[str, Offers],
    rows: list[dict[str, Any]],
    currency: str,
) -> tuple[list[Table], list[Chart], list[str]]:
    """Return the history table and chart of the cards asked for.

    Also return the names asked for that are no card.
    """
    asked = [
        name.strip()
        for name in context.parameters["cards"].split(SEPARATOR)
        if name.strip()
    ]
    if not asked:
        return [], [], []
    market = ONLINE if currency == TICKETS else PAPER
    named = {card.name.lower(): card for card in context.release("mtg").cards.values()}
    found = {name: named[name.lower()] for name in asked if name.lower() in named}
    lines = {
        name: history(offers[market].get(card.item_id, ()), rows, currency)
        for name, card in found.items()
    }
    points = [(name, day, price) for name, each in lines.items() for day, price in each]
    table = Table(
        "history",
        "One row a day a card asked for has a price: the lowest sell price in "
        f"{currency} that day among its playable printings sold in {market}.",
        ("card", "date", f"price ({currency})"),
        [(name, day.isoformat(), float(price)) for name, day, price in points],
    )
    drawn = [name for name in lines if lines[name]][: len(charts.OKABE_ITO)]
    shown = []
    if drawn:
        first = min(day for _name, day, _price in points)
        series = [
            Series(
                name, [((day - first).days, float(price)) for day, price in lines[name]]
            )
            for name in drawn
        ]
        title = f"Price a day, in {currency}"
        alt = (
            f"The lowest {currency} price a day since {first.isoformat()} of "
            + "; ".join(
                f"{name}, from {float(lines[name][0][1]):.2f} to "
                f"{float(lines[name][-1][1]):.2f}"
                for name in drawn
            )
            + "."
        )
        shown.append(
            Chart(
                "history",
                title,
                alt,
                "Each line is one card, labelled at its end; across is days since "
                f"{first.isoformat()}, up is the card's lowest price that day.",
                "A price over days reads best as a line, one a card.",
                "A day with no price for a card is skipped, not drawn at zero; the "
                f"chart shows at most {len(charts.OKABE_ITO)} cards, and the table "
                "holds every one asked for.",
                charts.line(
                    title, alt, f"days since {first.isoformat()}", currency, series
                ),
                "history",
            )
        )
    return [table], shown, [name for name in asked if name not in found]


def run(context: Context) -> Report:
    """Price every list in paper and online, and the history of the cards asked for."""
    currency = context.parameters["currency"].upper()
    kept = context.lists()
    copies, _loose = collected(context, kept)
    rows = context.rows("market", "prices")
    offers = offered(
        context.rows("catalog", "printings"),
        context.rows("catalog", "mtg_printings"),
        context.rows("catalog", "products"),
    )
    paper, online = (
        prices(offers[PAPER], rows, currency),
        prices(offers[ONLINE], rows, TICKETS),
    )
    per_list = [(each, needs(each, copies)) for each in kept]
    rows_lists, rows_cards = [], []
    for each, found in per_list:
        bought, whole = (
            total(found, paper, online=False),
            total(found, online, online=True),
        )
        rows_lists.append(
            (
                each.name,
                each.game,
                _amount(bought.value),
                float(bought.known),
                bought.unpriced,
                _amount(whole.value),
                float(whole.known),
                whole.unpriced,
            )
        )
        rows_cards += [
            (
                each.name,
                need.name,
                need.needed,
                need.short,
                _amount(paper.get(need.item_id or "")),
                _amount(online.get(need.item_id or "")),
            )
            for need in found
        ]
    history_tables, shown, unknown = _history(context, offers, rows, currency)
    vendors = [
        row
        for row in context.rows("market", "vendors")
        if row["currency"] in (currency, TICKETS)
    ]
    return Report(
        "Pricing",
        [
            f"Lists priced: {len(kept)}, as the paper still to buy in {currency}, and "
            "the whole list on Magic Online in event tickets. A price left empty is "
            "unknown, because a card in it has none."
        ]
        + (
            [f"No card is named {', '.join(unknown)}; it has no history."]
            if unknown
            else []
        ),
        [
            Table(
                "lists",
                f"One row a list: the paper still to buy in {currency}, and the whole "
                "list on Magic Online in tickets; each total is empty when a card in "
                "it has no price, with the part priced and the cards unpriced beside "
                "it.",
                (
                    "list",
                    "game",
                    "paper to buy",
                    "paper priced part",
                    "paper unpriced",
                    "online whole list",
                    "online priced part",
                    "online unpriced",
                ),
                rows_lists,
            ),
            Table(
                "cards",
                "One row a card of a list: the copies played, those still to buy, and "
                f"one copy's price in paper in {currency} and online in tickets; empty "
                "where it has none.",
                (
                    "list",
                    "card",
                    "needed",
                    "to buy",
                    f"paper ({currency})",
                    "online (TIX)",
                ),
                rows_cards,
            ),
            *history_tables,
        ],
        shown,
        [
            Decision(
                "A card's price",
                "the newest sell price of its cheapest playable printing in the market",
                "a list can be built from any printing a format allows, so the "
                "cheapest is what it costs",
                "A list kept for one printing.",
            ),
            Decision(
                "A card with no price",
                "unknown, and every total over it unknown, with the priced part beside "
                "it",
                "a missing price read as zero makes a list look cheaper than it is",
                "A price for it in the market dataset.",
            ),
            Decision(
                "Paper against online",
                "paper counts the copies still to buy; online counts the whole list in "
                "tickets",
                "the collection holds paper; a Magic Online account holds none of it",
                "An online collection kept beside the paper one.",
            ),
            Decision(
                "A plain basic land",
                "costs nothing",
                "basic lands are free at any table and in the Magic Online client",
                "Nothing in either market.",
            ),
        ],
        [Source(row["name"], row["attribution"]) for row in vendors],
    )


ANALYSIS = Analysis(
    "pricing",
    "What each list costs: the paper still to buy against the collection, and the "
    "whole list on Magic Online, with the daily price history of the cards named.",
    (*running.LISTS, "market"),
    run,
    (
        Parameter(
            "currency", str, "USD", "The currency paper is priced in: USD or EUR."
        ),
        Parameter(
            "cards",
            str,
            "",
            "Cards whose price history to draw, by name, parted by semicolons.",
        ),
    ),
)
