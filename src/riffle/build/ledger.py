"""Give the private dataset's ledger to the core as the core keeps a ledger.

The columns of ``ledger_transactions`` and ``ledger_entries`` are the core's own fields
(``core/contracts/sync/README.md``), so a transaction's record is its row with its lines
in order: money as decimal text, never a float; days as ISO dates; and an empty field
left out, since the core reads an absent amount as unknown. A transaction also says
whether the build inferred it by splitting one card's mixed day into a move and a buy.
"""

import json
from collections import defaultdict
from collections.abc import Iterable, Mapping
from datetime import date
from decimal import Decimal
from typing import Any

import riffle_core

TRANSACTION = ("kind", "date", "inferred", "note", "scan_id", "import_id")
"""The columns of ``ledger_transactions`` the core keeps in a transaction's record."""
ENTRY = (
    "holding_id",
    "qty",
    "account_id",
    "amount",
    "currency",
    "basis_home",
    "home_currency",
    "rate",
    "rate_source",
    "rate_date",
    "acquired_on",
    "acquired_in",
)
"""The columns of ``ledger_entries`` the core keeps in a line."""


def records(
    transactions: Iterable[Mapping[str, Any]], entries: Iterable[Mapping[str, Any]]
) -> list[riffle_core.Record]:
    """Return each transaction as a row of the core's ledger, in the order given.

    Args:
        transactions: Rows of the private dataset's ``ledger_transactions``.
        entries: Rows of its ``ledger_entries``.
    """
    lines: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for row in sorted(entries, key=lambda row: row["line"]):
        lines[row["transaction_id"]].append(
            _written({name: row[name] for name in ENTRY})
        )
    return [
        riffle_core.Record(
            id=row["transaction_id"],
            version=1,
            record=json.dumps(
                {
                    **_written({name: row[name] for name in TRANSACTION}),
                    "entries": lines[row["transaction_id"]],
                }
            ),
            quantity=None,
            current=None,
            pending=False,
        )
        for row in transactions
    ]


def _written(values: Mapping[str, Any]) -> dict[str, Any]:
    """Return the non-empty fields, money as decimal text and days as ISO dates."""
    written: dict[str, Any] = {}
    for name, value in values.items():
        if isinstance(value, Decimal):
            written[name] = format(value, "f")
        elif isinstance(value, date):
            written[name] = value.isoformat()
        elif value is not None:
            written[name] = value
    return written
