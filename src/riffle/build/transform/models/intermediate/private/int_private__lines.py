"""Read every version of the owner's list files through the core's list reader.

Each version is read and resolved against the served catalog's names and printings as
the core does on every device, so a list reads the same here as in the apps. A line the
reader cannot resolve keeps its section and count, with no item.
"""

from typing import Any

import pyarrow as pa
import riffle_core

COLUMNS = (
    ("name", pa.string()),
    ("capture_stamp", pa.timestamp("us")),
    ("title", pa.string()),
    ("line", pa.int32()),
    ("section", pa.string()),
    ("item_id", pa.string()),
    ("product_id", pa.string()),
    ("qty", pa.int32()),
    ("options", pa.list_(pa.string())),
    ("tags", pa.list_(pa.string())),
)


def model(dbt: Any, session: Any) -> pa.Table:
    """Return every line of every version of the owner's lists, as the core reads it."""
    dbt.config(materialized="table")
    names = [
        riffle_core.NameRow(item_id, name, None)
        for item_id, name in dbt.ref("int_private__names")
        .filter("game_id = 'mtg'")
        .project("item_id, name")
        .order("item_id, name")
        .fetchall()
    ]
    products = [
        riffle_core.ProductRow(product_id, item_id, set_code, number, [])
        for product_id, item_id, set_code, number in dbt.ref(
            "int_private__printings"
        ).fetchall()
    ]
    rows = []
    for name, stamp, text in (
        dbt.ref("stg_lists__files__v1").project("name, capture_stamp, text").fetchall()
    ):
        read = riffle_core.parse_list("mtg", text)
        resolved = riffle_core.resolve_list(read, names, products, None)
        rows += [
            (
                name,
                stamp,
                read.title,
                each.entry.line,
                each.entry.section,
                each.item_id,
                each.product_id,
                each.entry.count,
                list(each.entry.options),
                list(each.entry.tags),
            )
            for each in resolved.entries
        ]
    return pa.table(
        {column: [row[n] for row in rows] for n, (column, _kind) in enumerate(COLUMNS)},
        schema=pa.schema(COLUMNS),
    )
