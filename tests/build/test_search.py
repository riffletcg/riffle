"""The search dataset as the core's search reads it.

Each of Magic's fields matches as the catalog says.
"""

import json
import re
from decimal import Decimal

import pytest
import riffle_core

from riffle import build, curation
from riffle.build import search
from tests.build.support import golden, rows, table

FIELDS = (
    build.project.TRANSFORM.parents[3] / "core" / "contracts" / "query" / "fields.json"
)
LISTED = {"section", "count"}
"""The fields only a list's lines have, which no row of a release holds."""


def current(row: dict) -> bool:
    """Say whether the search holds a row: neither folded into another nor retired."""
    return row["merged_into"] is None and row["retired_at"] is None


def printings() -> list[dict]:
    """Return Magic's current printings with their cards, statuses, and frames."""
    root, _made = golden()
    cards = {row["item_id"]: row for row in rows(root, "cards")}
    magic = {row["item_id"]: row for row in rows(root, "mtg_cards")}
    variants = {row["product_id"]: row for row in rows(root, "mtg_printings")}
    items = {row["item_id"]: row for row in rows(root, "items") if current(row)}
    sets = {row["set_id"]: row for row in rows(root, "sets")}
    products = {
        row["product_id"]: row for row in rows(root, "products") if current(row)
    }
    statuses: dict[str, dict[str, str]] = {}
    for row in rows(root, "legalities", market="all"):
        statuses.setdefault(row["item_id"], {})[row["format"]] = row["status"]
    found = []
    for printing in rows(root, "printings", game_id="mtg"):
        product = products.get(printing["product_id"])
        if product is not None and printing["item_id"] in items:
            extra = json.loads(cards.get(printing["item_id"], {}).get("extra") or "{}")
            found.append(
                printing
                | {
                    "item": items[printing["item_id"]],
                    "card": cards.get(printing["item_id"], {}),
                    "magic": magic.get(printing["item_id"], {}),
                    "variant": variants.get(printing["product_id"], {}),
                    "extra": extra,
                    "set": sets[product["set_id"]]["code"].lower(),
                    "date": product["released_at"]
                    or sets[product["set_id"]]["released_at"],
                    "statuses": statuses.get(printing["item_id"], {}),
                    "prices": newest(printing["product_id"]),
                }
            )
    return found


def newest(product_id: str) -> dict[str, Decimal]:
    """Return a nonfoil printing's newest lowest sell price by currency.

    Only publishable sources count.
    """
    root, _made = golden()
    published = {
        name
        for name, defined in curation.sources().items()
        if not defined.get("internal_only")
    }
    held = [
        row
        for row in table(
            root,
            "market",
            "prices",
            product_id=product_id,
            kind="sell",
            finish="nonfoil",
        )
        if row["source"] in published
    ]
    found = {}
    for currency in {row["currency"] for row in held}:
        priced = [row for row in held if row["currency"] == currency]
        day = max(row["date"] for row in priced)
        found[currency.lower()] = min(
            row["price"] for row in priced if row["date"] == day
        )
    return found


def number(value) -> float | None:
    return None if value in (None, "") else float(value)


CASES = {
    "c>=r": lambda p: "R" in (p["magic"].get("colors") or []),
    "id<=r": lambda p: (
        p["magic"] != {} and set(p["magic"].get("color_identity") or []) <= {"R"}
    ),
    "mv=1": lambda p: p["magic"].get("mana_value") == 1,
    "cost=1": lambda p: p["magic"].get("mana_value") == 1,
    "mana:{R}": lambda p: "{R}" in (p["magic"].get("mana_cost") or ""),
    "pow>=2": lambda p: (number(p["extra"].get("power")) or 0) >= 2,
    "tou>=2": lambda p: (number(p["extra"].get("toughness")) or 0) >= 2,
    "loyalty>=1": lambda p: (number(p["extra"].get("loyalty")) or 0) >= 1,
    "frame:2015": lambda p: p["variant"].get("frame") == "2015",
    "border:black": lambda p: p["variant"].get("border") == "black",
    "is:promo": lambda p: p["variant"].get("promo") is True,
    "r:rare": lambda p: p["rarity"] == "rare",
    "name:bolt": lambda p: "bolt" in p["item"]["name"].lower(),
    "o:damage": lambda p: "damage" in (p["card"].get("rules_text") or "").lower(),
    "t:artifact": lambda p: "artifact" in (p["card"].get("type_line") or "").lower(),
    "faction:rebel": lambda p: False,
    "s:tst": lambda p: p["set"] == "tst",
    "number:10": lambda p: p["collector_number"] == "10",
    "finish:foil": lambda p: "foil" in p["finishes"],
    "lang:ja": lambda p: p["lang"] == "ja",
    "f:modern": lambda p: p["statuses"].get("modern") in ("legal", "restricted"),
    "banned:legacy": lambda p: p["statuses"].get("legacy") == "banned",
    "restricted:vintage": lambda p: p["statuses"].get("vintage") == "restricted",
    "usd<2": lambda p: "usd" in p["prices"] and p["prices"]["usd"] < 2,
    "eur>1": lambda p: "eur" in p["prices"] and p["prices"]["eur"] > 1,
    "tix>0": lambda p: "tix" in p["prices"] and p["prices"]["tix"] > 0,
    "otag:ramp": lambda p: False,
    "art:ring": lambda p: False,
    "component:token": lambda p: p["item"]["component"] == "token",
    "date>=2026-01-01": lambda p: (
        p["date"] is not None and p["date"].isoformat() >= "2026-01-01"
    ),
}
"""A search for each field Magic's searches know, and what it must match.

Both are read from the catalog alone."""


def test_every_field_magics_searches_know_is_a_column_of_the_search_dataset():
    fields = {
        each["column"] for each in json.loads(FIELDS.read_text(encoding="utf-8"))["mtg"]
    }
    columns = {
        column.name
        for model in build.declared().released()
        if model.dataset == "search"
        for column in model.columns
    }

    assert fields - LISTED <= columns


def test_every_field_magics_searches_know_is_searched_here():
    known = json.loads(FIELDS.read_text(encoding="utf-8"))["mtg"]
    named = {name: each["column"] for each in known for name in each["names"]}
    asked = {named[re.split(r"[:<>=]", query)[0]] for query in CASES}

    assert all(riffle_core.check_query("mtg", query).errors == [] for query in CASES)
    assert asked == {each["column"] for each in known} - LISTED


@pytest.mark.parametrize("query", sorted(CASES))
def test_a_search_on_a_device_matches_the_printings_the_catalog_says_it_should(query):
    root, made = golden()
    held = search.dataset(made.id, "mtg", root=root).rows

    matched = riffle_core.search("mtg", query, held, None)

    assert matched.errors == []
    assert sorted(matched.ids) == sorted(
        each["product_id"] for each in printings() if CASES[query](each)
    )


def test_the_search_dataset_has_a_row_for_every_printing_the_catalog_keeps():
    root, made = golden()

    joined = search.dataset(made.id, "mtg", root=root)

    assert sorted(each.product_id for each in joined.products) == sorted(
        each["product_id"] for each in printings()
    )


def test_a_magic_printing_leaves_card_id_edition_and_art_variation_to_collection_csv():
    root, _made = golden()

    held = table(root, search.DATASET, search.PRINTINGS, game_id="mtg")

    assert held
    assert {(row["card_id"], row["edition"], row["art_variation"]) for row in held} == {
        (None, None, None)
    }


def test_a_magic_printing_carries_its_frame_border_and_promo_as_the_catalog_has_them():
    root, _made = golden()
    looks = {
        row["product_id"]: (row["frame"], row["border"], row["promo"])
        for row in rows(root, "mtg_printings")
    }

    held = {
        row["product_id"]: (row["frame"], row["border"], row["promo"])
        for row in table(root, search.DATASET, search.PRINTINGS, game_id="mtg")
    }

    assert held == {product: looks[product] for product in held}
    assert {(border, promo) for _frame, border, promo in held.values()} >= {
        ("gold", False),
        ("black", True),
    }


def test_the_search_dataset_a_device_downloads_is_its_three_tables_and_small():
    size = {
        table.table: table.bytes
        for table in golden()[1].tables
        if table.dataset == search.DATASET
    }

    assert set(size) == {search.ITEMS, search.PRINTINGS, search.NAMES}
    assert 0 < sum(size.values()) < 100_000
