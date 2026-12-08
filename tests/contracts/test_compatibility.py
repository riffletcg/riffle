"""A build's schemas against the last release's.

Each change is named, and each that breaks a reader is marked.
"""

import copy
import json

import pytest

from riffle import build
from riffle.build import contracts
from riffle.releases import versions

RELEASED = {
    f"{model.dataset}.{model.table}": model for model in build.declared().released()
}


def released(name: str) -> dict:
    """Return a table's schema file, as the last release holds it."""
    return json.loads(contracts.path(RELEASED[name]).read_text(encoding="utf-8"))


def changed(name: str, change) -> tuple[str, list[str]]:
    before = released(name)
    after = copy.deepcopy(before)
    change(after)
    return versions.changes(before, after)


def column(nullable: bool) -> dict:
    return {
        "name": "note",
        "nullable": nullable,
        "type": {"name": "utf8"},
        "children": [],
        "metadata": [],
    }


def key(columns: list[str]):
    def keyed(document: dict) -> None:
        document["metadata"] = [
            each | {"value": json.dumps(columns)} if each["key"] == "key" else each
            for each in document["metadata"]
        ]

    return keyed


@pytest.mark.parametrize("name", sorted(RELEASED))
def test_a_table_whose_schema_is_unchanged_has_no_change(name):
    assert versions.changes(released(name), released(name)) == (versions.NONE, [])


def test_an_optional_column_added_is_allowed_within_a_version():
    found = changed("market.prices", lambda after: after["fields"].append(column(True)))

    assert found == (versions.ADDITIVE, ["column note added"])


def test_a_required_column_added_needs_a_major_bump():
    found = changed(
        "market.prices", lambda after: after["fields"].append(column(False))
    )

    assert found == (versions.BREAKING, ["column note added, always with a value"])


def test_a_column_removed_or_renamed_needs_a_major_bump():
    def renamed(after: dict) -> None:
        after["fields"][-1]["name"] = "changed_at"

    kind, said = changed("metagame.events", renamed)

    assert kind == versions.BREAKING
    assert said == [
        "column updated_at removed",
        "column changed_at added, always with a value",
    ]


def test_a_column_whose_type_changes_needs_a_major_bump():
    def retyped(after: dict) -> None:
        price = next(field for field in after["fields"] if field["name"] == "price")
        price["type"] = {"name": "floatingpoint", "precision": "DOUBLE"}

    assert changed("market.prices", retyped) == (
        versions.BREAKING,
        ["column price changed type"],
    )


def test_a_key_that_changes_needs_a_major_bump():
    kind, said = changed("search.search_items", key(["item_id", "game_id"]))

    assert kind == versions.BREAKING
    assert said == ['key changed from ["item_id"] to ["item_id", "game_id"]']
