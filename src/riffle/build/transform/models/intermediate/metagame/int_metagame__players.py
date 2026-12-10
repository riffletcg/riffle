"""Give each player a source names a keyed pseudonym, and keep the handle beside it.

The handle is normalised as the core normalises it, so one player written two ways is
one player. This table is never released: the metagame's lists carry only the id, and
the private dataset alone keeps the handle.
"""

from typing import Any

import pyarrow as pa
import riffle_core

from riffle.build import players


def model(dbt: Any, session: Any) -> pa.Table:
    """Return each handle a source names, with its player's pseudonym."""
    dbt.config(materialized="table")
    secret = players.key()
    seen = (
        dbt.ref("int_metagame__lists")
        .project("source, handle")
        .distinct()
        .order("source, handle")
        .fetchall()
    )
    rows = [
        (
            source,
            handle,
            players.pseudonym(source, riffle_core.normalize_handle(handle).text, secret)
            if secret
            else None,
        )
        for source, handle in seen
        if handle
    ]
    return pa.table(
        {
            name: [row[n] for row in rows]
            for n, name in enumerate(("source", "handle", "player_id"))
        },
        schema=pa.schema(
            [
                ("source", pa.string()),
                ("handle", pa.string()),
                ("player_id", pa.string()),
            ]
        ),
    )
