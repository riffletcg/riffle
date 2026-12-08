"""Read the owner's holdings and books from a build.

It also values his holdings and works out his gains.
"""

from collections import defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from datetime import date, datetime
from decimal import Decimal
from pathlib import Path
from typing import Any

import riffle_core

import riffle.build as build
import riffle.build.ledger as core_ledger

INVENTORY = "inventory"
"""The type of the account whose lines are the copies a lot holds."""
SELL = "sell"


@dataclass(frozen=True)
class Holding:
    """A lot: one printing in one finish, condition, and language, in one place.

    Attributes:
        holding_id: The lot.
        product_id: The printing; empty where the catalog knows none the export names.
        finish: The finish, as the catalog names it.
        lang: The language.
        condition: The condition, on the scale the export uses.
        location_id: Where the lot is kept.
        note: What the export said of a lot the catalog does not know.
        qty: How many copies the lot holds now.
        created_at: When the first export that held it was made.
    """

    holding_id: str
    product_id: str | None
    finish: str | None
    lang: str | None
    condition: str | None
    location_id: str | None
    note: str | None
    qty: int
    created_at: datetime


@dataclass(frozen=True)
class Valued:
    """A lot with the price of one copy and what the lot is worth.

    Both are empty when no price is known.
    """

    holding: Holding
    unit: Decimal | None
    worth: Decimal | None


@dataclass(frozen=True)
class Values:
    """What the lots are worth in one currency, a lot at a time, and in all."""

    currency: str
    lots: tuple[Valued, ...]

    @property
    def total(self) -> Decimal:
        """Return what the priced lots are worth together."""
        return sum(
            (each.worth for each in self.lots if each.worth is not None), Decimal(0)
        )

    @property
    def unpriced(self) -> tuple[Holding, ...]:
        """Return the lots with no price in the currency."""
        return tuple(each.holding for each in self.lots if each.unit is None)


@dataclass(frozen=True)
class Line:
    """A transaction line in the core's ledger: copies moved, or money posted.

    Money is an exact decimal beside its currency's code, and is empty when unknown,
    never zero; a transaction states it on every line or on none.

    Attributes:
        line: Its place in the transaction.
        account_id: The account it posts to.
        account: The account's type.
        qty: Copies added, or taken when negative; empty on a line that names only an
            account.
        amount: What copies added cost, what was got for copies taken, or what the
            account gained.
        currency: The amount's currency.
        holding_id: The lot.
        acquired_on: For copies added, the day they were first acquired.
        acquired_in: For copies taken, the transaction that acquired them, when it is
            named.
        basis_home: The amount in the home currency, fixed on the day the money moved.
        home_currency: The home currency.
        rate: The rate the home amount was worked out at.
        rate_source: Where the rate came from.
        rate_date: The rate's day.
    """

    line: int
    account_id: str
    account: str
    qty: int | None
    amount: Decimal | None
    currency: str | None
    holding_id: str | None
    acquired_on: date | None
    acquired_in: str | None
    basis_home: Decimal | None
    home_currency: str | None
    rate: Decimal | None
    rate_source: str | None
    rate_date: date | None


@dataclass(frozen=True)
class Transaction:
    """One transaction of the owner's books, with its lines in order.

    Attributes:
        transaction_id: The transaction.
        date: The day it happened.
        kind: The operation that wrote it, such as ``acquire``.
        note: The owner's note.
        scan_id: The scan whose copy it moves.
        import_id: The import it belongs to.
        lines: Its lines, in order.
    """

    transaction_id: str
    date: date
    kind: str
    note: str | None
    scan_id: str | None
    import_id: str | None
    lines: tuple[Line, ...]


def _rows(build_id: str, table: str, root: Path | None) -> list[dict[str, Any]]:
    return build.rows(build_id, build.PRIVATE, table, root=root)


def _counts(
    entries: Iterable[Mapping[str, Any]], inventory: set[str]
) -> dict[str, int]:
    """Return each lot's copies: the sum of its lines on the inventory account."""
    held: dict[str, int] = defaultdict(int)
    for entry in entries:
        if entry["account_id"] in inventory and entry["holding_id"] is not None:
            held[entry["holding_id"]] += entry["qty"] or 0
    return held


def holdings(
    build_id: str = build.CURRENT, *, root: Path | None = None
) -> list[Holding]:
    """Return each lot the collection holds copies of now, in a build's private dataset.

    Args:
        build_id: The build to read; the one the private dataset is read from now when
            not given.
        root: The data directory; the one in use when not given.
    """
    inventory = {
        row["account_id"]
        for row in _rows(build_id, "ledger_accounts", root)
        if row["type"] == INVENTORY
    }
    counts = _counts(_rows(build_id, "ledger_entries", root), inventory)
    found = [
        Holding(
            holding_id=row["holding_id"],
            product_id=row["product_id"],
            finish=row["finish"],
            lang=row["lang"],
            condition=row["condition"],
            location_id=row["location_id"],
            note=row["note"],
            qty=counts.get(row["holding_id"], 0),
            created_at=row["created_at"],
        )
        for row in _rows(build_id, "holdings", root)
    ]
    return sorted(
        (each for each in found if each.qty > 0), key=lambda each: each.holding_id
    )


def newest(
    prices: Iterable[Mapping[str, Any]], currency: str
) -> dict[tuple[str, str], Decimal]:
    """Return each printing and finish's lowest sell price on the newest day it has one.

    Args:
        prices: Rows of the market dataset's ``prices`` table.
        currency: The currency; only prices given in it are read.
    """
    found: dict[tuple[str, str], tuple[date, Decimal]] = {}
    for row in prices:
        if (
            row["kind"] == SELL
            and row["currency"] == currency
            and row["price"] is not None
        ):
            key = (row["product_id"], row["finish"])
            held = found.get(key)
            if held is None or (row["date"], -row["price"]) > (held[0], -held[1]):
                found[key] = (row["date"], Decimal(row["price"]))
    return {key: price for key, (_day, price) in found.items()}


def value(
    holdings: Sequence[Holding],
    prices: Iterable[Mapping[str, Any]],
    currency: str = "USD",
) -> Values:
    """Value each lot at the lowest sell price of its printing and finish.

    The price is from the newest day priced.

    Args:
        holdings: The lots to value, as ``holdings`` returns them.
        prices: Rows of the market dataset's ``prices`` table.
        currency: The currency to value in; only prices given in it are read.
    """
    found = newest(prices, currency)
    lots = []
    for each in holdings:
        unit = found.get((each.product_id or "", each.finish or ""))
        lots.append(Valued(each, unit, None if unit is None else unit * each.qty))
    return Values(currency, tuple(lots))


def cheapest(
    priced: Mapping[tuple[str, str], Decimal],
    offers: Mapping[str, Iterable[tuple[str, str]]],
) -> dict[str, Decimal]:
    """Price each card at the lowest of its printings' and finishes' newest prices.

    Args:
        priced: Each printing and finish's newest price, as ``newest`` returns them.
        offers: Each card's printings and finishes that count, by card; a card none of
            whose printings has a price is left out, never priced at nothing.
    """
    found = {}
    for card, keys in offers.items():
        known = [price for key in keys if (price := priced.get(key)) is not None]
        if known:
            found[card] = min(known)
    return found


def ledger(
    build_id: str = build.CURRENT, *, root: Path | None = None
) -> list[Transaction]:
    """Return every transaction of the owner's books, by date, with its lines in order.

    Args:
        build_id: The build to read; the one the private dataset is read from now when
            not given.
        root: The data directory; the one in use when not given.
    """
    accounts = {
        row["account_id"]: row["type"]
        for row in _rows(build_id, "ledger_accounts", root)
    }
    lines: dict[str, list[Line]] = defaultdict(list)
    for row in _rows(build_id, "ledger_entries", root):
        entry = {name: row[name] for name in core_ledger.ENTRY}
        lines[row["transaction_id"]].append(
            Line(line=row["line"], account=accounts[row["account_id"]], **entry)
        )
    found = [
        Transaction(
            transaction_id=row["transaction_id"],
            date=row["date"],
            kind=row["kind"],
            note=row["note"],
            scan_id=row["scan_id"],
            import_id=row["import_id"],
            lines=tuple(
                sorted(lines[row["transaction_id"]], key=lambda each: each.line)
            ),
        )
        for row in _rows(build_id, "ledger_transactions", root)
    ]
    return sorted(found, key=lambda each: (each.date, each.transaction_id))


def gains(
    build_id: str = build.CURRENT, *, root: Path | None = None
) -> riffle_core.Gains:
    """Return the core's gains and losses of the copies the owner's books took.

    The core replays the books by day, takes the copies a line names or else the oldest,
    and leaves out, with its problem, a transaction that does not hold to its ledger
    rule.

    Args:
        build_id: The build to read; the one the private dataset is read from now when
            not given.
        root: The data directory; the one in use when not given.
    """
    given = core_ledger.records(
        _rows(build_id, "ledger_transactions", root),
        _rows(build_id, "ledger_entries", root),
    )
    return riffle_core.ledger_gains(given)
