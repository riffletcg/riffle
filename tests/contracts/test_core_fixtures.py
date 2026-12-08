"""The core's made-up releases agree with the tables a build releases.

This is the build's side of the contract.
"""

import json
from datetime import date

import pytest

from riffle import build
from riffle.build import contracts, search

FIXTURES = build.project.TRANSFORM.parents[3] / "core" / "contracts" / "fixtures"
RELEASED = {
    (model.dataset, model.table): model for model in build.declared().released()
}
SEARCHED = {
    column.name: column.type
    for (dataset, _table), model in RELEASED.items()
    if dataset == search.DATASET
    for column in model.columns
}
NOT_YET = {"mtg": set(), "fab": set(), "swl": {"points", "rank"}}
"""The fields a game's made-up rows hold that no released table has yet.

They are the game's own search fields."""


def fixture(game: str) -> dict:
    return json.loads((FIXTURES / f"{game}.json").read_text(encoding="utf-8"))


def fits(value, kind: str) -> bool:
    """Return whether a made-up row's value is one a column of the type holds.

    The value is as a row gives it.
    """
    arrow = contracts.arrow(kind)
    if isinstance(value, dict):
        return all(isinstance(each, str) for each in value.values()) and str(
            arrow
        ).startswith("map")
    if isinstance(value, list):
        return str(arrow).startswith("list") and all(
            isinstance(each, str) for each in value
        )
    if isinstance(value, bool):
        return str(arrow) == "bool"
    if isinstance(value, int | float):
        return str(arrow) in {"int16", "int32", "int64", "float", "double"}
    if str(arrow) == "date32[day]":
        return date.fromisoformat(value) is not None
    return str(arrow) == "string"


@pytest.mark.parametrize("game", sorted(NOT_YET))
def test_every_field_of_a_games_made_up_rows_is_a_released_column_but_the_not_yet_ones(
    game,
):
    held = {name for row in fixture(game)["rows"] for name in row["fields"]}

    assert held - set(SEARCHED) == NOT_YET[game]


@pytest.mark.parametrize("game", sorted(NOT_YET))
def test_each_value_of_a_made_up_row_is_of_its_columns_type(game):
    for row in fixture(game)["rows"]:
        for name, value in row["fields"].items():
            # A row's name may be every name its item goes by, as the search gives it.
            kind = SEARCHED.get(name)
            if kind is not None and not (name == "name" and isinstance(value, list)):
                assert fits(value, kind), (game, row["id"], name)


def test_the_names_and_products_a_list_resolves_against_are_released_columns():
    catalog = {
        column.name
        for (dataset, _table), model in RELEASED.items()
        if dataset == "catalog"
        for column in model.columns
    }
    names = {name for row in fixture("mtg")["names"] for name in row}
    products = {name for row in fixture("mtg")["products"] for name in row}

    assert names <= {
        column.name for column in RELEASED[(search.DATASET, search.NAMES)].columns
    }
    assert products - {"set_code", "external_ids"} <= catalog
    assert {"code", "external_id"} <= catalog
