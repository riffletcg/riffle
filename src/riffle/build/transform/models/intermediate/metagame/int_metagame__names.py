"""Resolve each deck-list card name to its catalog item through the core's list reader.

Every distinct name is read once, as one line of a list, and matched against every name
the catalog's cards go by, so a name is resolved as the core resolves it on every
device. A name that matches no card, or more than one, has no item.
"""

from typing import Any

import pyarrow as pa
import riffle_core


def model(dbt: Any, session: Any) -> pa.Table:
    """Return each card name the deck lists give, with the item it resolves to."""
    dbt.config(materialized="table")
    names = [
        row[0]
        for row in dbt.ref("int_metagame__entries")
        .project("name")
        .distinct()
        .order("name")
        .fetchall()
    ]
    known = (
        dbt.ref("int_metagame__catalog_names")
        .filter("game_id = 'mtg'")
        .order("item_id, name")
        .fetchall()
    )
    read = riffle_core.parse_list("mtg", "".join(f"1 {name}\n" for name in names))
    resolved = riffle_core.resolve_list(
        read,
        [riffle_core.NameRow(item_id, name, None) for _game, item_id, name in known],
        [],
        None,
    )
    # A line of the list is a name's place in the list of names, counted from one.
    found = {each.entry.line: each.item_id for each in resolved.entries}
    return pa.table(
        {
            "name": names,
            "item_id": [found.get(line) for line in range(1, len(names) + 1)],
        },
        schema=pa.schema([("name", pa.string()), ("item_id", pa.string())]),
    )
