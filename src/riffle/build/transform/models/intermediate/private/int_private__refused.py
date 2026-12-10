"""Check each transaction of the owner's books by the core's ledger rule.

The books are given to the core as a device's ledger is, so a transaction an app or the
service would refuse is found here by the same rule, never by a copy of it.
"""

from typing import Any

import pyarrow as pa
import riffle_core

from riffle.build import ledger

COLUMNS = (
    ("transaction_id", pa.string()),
    ("code", pa.string()),
    ("path", pa.string()),
)


def _rows(relation: Any) -> list[dict[str, Any]]:
    return [
        dict(zip(relation.columns, row, strict=True)) for row in relation.fetchall()
    ]


def model(dbt: Any, session: Any) -> pa.Table:
    """Return each problem the core finds with a transaction of the owner's books."""
    dbt.config(materialized="table")
    given = ledger.records(
        _rows(dbt.ref("ledger_transactions")), _rows(dbt.ref("ledger_entries"))
    )
    refused = [
        # The core's path starts with the transaction's place among those it was given.
        (given[int(problem.path.split("/")[2])].id, problem.code, problem.path)
        for problem in riffle_core.ledger_gains(given).problems
        if problem.severity == riffle_core.Severity.Error
    ]
    return pa.table(
        {
            column: [row[n] for row in refused]
            for n, (column, _kind) in enumerate(COLUMNS)
        },
        schema=pa.schema(COLUMNS),
    )
