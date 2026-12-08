"""Fold every name of an item, as the core compares names, from every place it is named.

An item is named by its own name, by each of its faces' names, by each translation of
it, and by the name printed on each of its printings. The core folds a name once (NFKC,
case folding, and no combining marks), so the folded form here is the one every device
compares a search with.

A Flesh and Blood card is told apart from another of its name by its pitch, which a list
line writes as a colour, as in ``Sink Below (red)``; every name of such a card carries
it.
"""

from datetime import datetime
from typing import Any

import pyarrow as pa
import riffle_core

FROM = ("item", "face", "translation", "printed")
PITCHES = {1: "red", 2: "yellow", 3: "blue"}
"""The colour each pitch value is written as in list text."""


def model(dbt: Any, session: Any) -> pa.Table:
    """Return each name every item goes by, folded, with where it is from."""
    dbt.config(materialized="table")
    named = [
        dbt.ref("items").project("item_id, 'en' as lang, name, game_id, updated_at"),
        dbt.ref("faces").project("item_id, 'en' as lang, name, game_id, updated_at"),
        dbt.ref("item_translations").project(
            "item_id, lang, name, game_id, updated_at"
        ),
        dbt.ref("printed_faces")
        .set_alias("faces")
        .join(
            dbt.ref("printings").set_alias("printings"),
            "faces.product_id = printings.product_id",
        )
        .filter("faces.printed_name is not null")
        .project(
            "printings.item_id, printings.lang, faces.printed_name, printings.game_id, "
            "faces.updated_at"
        ),
    ]
    qualifiers = {
        item_id: PITCHES[pitch]
        for item_id, pitch in dbt.ref("fab_cards").project("item_id, pitch").fetchall()
        if pitch in PITCHES
    }
    rows: dict[tuple[str, str, str], tuple[str, str, str, datetime]] = {}
    for kind, relation in zip(FROM, named, strict=True):
        for item_id, lang, name, game_id, updated_at in relation.order(
            "all"
        ).fetchall():
            if (item_id, lang, name) not in rows:
                rows[(item_id, lang, name)] = (
                    riffle_core.fold_name(name).text,
                    kind,
                    game_id,
                    updated_at,
                )
    ordered = sorted(rows.items())
    columns = {
        "item_id": [key[0] for key, _held in ordered],
        "lang": [key[1] for key, _held in ordered],
        "name": [key[2] for key, _held in ordered],
        "folded": [held[0] for _key, held in ordered],
        "qualifier": [qualifiers.get(key[0]) for key, _held in ordered],
        "from": [held[1] for _key, held in ordered],
        "game_id": [held[2] for _key, held in ordered],
        "updated_at": [held[3] for _key, held in ordered],
    }
    return pa.table(
        columns,
        schema=pa.schema(
            [
                *((name, pa.string()) for name in list(columns)[:-1]),
                ("updated_at", pa.timestamp("us")),
            ]
        ),
    )
