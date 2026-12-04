"""The owner's private dataset: built from his exports and lists over the served build, never released."""

from datetime import date
from decimal import Decimal

import pytest

from riffle import build, collection
from riffle.build import contracts, identity
from riffle.releases import staging
from tests.build import catalog, owner
from tests.build.support import copied, golden, owned, printing, rows, scratch, table
from tests.providers.support import NOW

BOLT = printing("bolt/tst")
SOL_RING = identity.derive("scryfall", catalog.SOL_RING_ALPHA)


def private(kept: str, **having) -> list[dict]:
    return table(owned()[0], build.PRIVATE, kept, **having)


def held() -> dict[tuple, int]:
    """Return how many copies each lot holds now, by its printing, finish, and binder's name."""
    root, _made = owned()
    places = {row["location_id"]: row["name"] for row in private("locations")}
    return {
        (each.product_id, each.finish, places.get(each.location_id)): each.qty
        for each in collection.holdings(root=root)
    }


def test_each_lot_holds_what_the_newest_export_says_and_a_card_the_catalog_lacks_is_kept_with_a_note():
    (mystery,) = private("holdings", product_id=None)

    assert held() == {
        (BOLT, "nonfoil", "Trade"): 3,
        (BOLT, "foil", "Keep"): 1,
        (SOL_RING, "nonfoil", "Keep"): 1,
        (None, "nonfoil", "Box"): 2,
    }
    assert mystery["note"] == "Mystery Card XXX 1"


def test_a_lot_every_copy_left_is_emptied_by_the_export_that_first_held_none():
    (gone,) = [row for row in private("holdings") if row["emptied_at"] is not None]

    assert (gone["product_id"], gone["finish"], gone["emptied_at"].date()) == (
        BOLT,
        "foil",
        date(2026, 12, 2),
    )


def test_the_first_export_opens_the_books_and_each_later_change_is_a_transaction_of_its_kind():
    root, _made = owned()

    kinds = sorted(each.kind for each in collection.ledger(root=root))

    assert kinds == [
        "acquire",
        "dispose",
        "opening_balance",
        "opening_balance",
        "opening_balance",
        "transfer",
    ]


def test_every_transaction_balances_in_copies():
    root, _made = owned()

    for each in collection.ledger(root=root):
        assert sum(line.qty or 0 for line in each.lines) == 0, each.kind


def test_a_copy_bought_with_its_price_has_that_cost_and_one_moved_keeps_none():
    root, _made = owned()
    lines = {each.kind: each.lines for each in collection.ledger(root=root)}

    (bought,) = [line for line in lines["acquire"] if line.account == collection.INVENTORY]
    moved = [line for line in lines["transfer"] if line.qty and line.qty > 0]

    assert (bought.unit_cost, bought.cost_currency, bought.amount) == (
        Decimal("2000"),
        "USD",
        Decimal("2000"),
    )
    assert [(line.unit_cost, line.acquired_on) for line in moved] == [(None, None)]


def test_holdings_are_valued_at_the_newest_lowest_sell_price_in_one_currency():
    root, _made = owned()
    prices = table(root, "market", "prices")

    valued = collection.value(collection.holdings(root=root), prices, "USD")

    worth = {(each.holding.product_id, each.holding.finish): each.worth for each in valued.lots}
    # Card Kingdom's excellent copy, at 1.19, is the lowest of the day's prices in dollars.
    assert worth[(BOLT, "nonfoil")] == Decimal("1.19") * 3
    assert worth[(SOL_RING, "nonfoil")] == Decimal("2499.99")
    assert [each.note for each in valued.unpriced] == ["Mystery Card XXX 1"]
    assert valued.total == sum(value for value in worth.values() if value is not None)


def test_a_list_file_is_one_list_with_a_version_for_each_time_it_changed():
    (deck,) = private("lists")
    versions = sorted((row["version"], row["parent_version"]) for row in private("list_versions"))

    assert (deck["path"], deck["current_version"], deck["visibility"]) == (owner.DECK, 2, "private")
    assert versions == [(1, None), (2, 1)]


def test_each_line_of_a_list_is_resolved_through_the_cores_list_reader():
    cards = {row["item_id"]: row["name"] for row in rows(golden()[0], "items", collectible=True)}

    lines = sorted(
        (row["section_id"], cards.get(row["item_id"]), row["qty"])
        for row in private("list_entries", version=2)
    )

    assert lines == [
        ("main", "Fire // Ice", 1),
        ("main", "Lightning Bolt", 4),
        ("main", "Sol Ring", 1),
        ("sideboard", "Fire // Ice", 2),
    ]


def test_no_release_and_no_contract_can_hold_the_private_dataset(tmp_path):
    every = build.declared().tables()
    kept = [model for model in every if model.dataset == build.PRIVATE]

    written = contracts.write(every, tmp_path)

    assert kept != []
    assert [model for model in build.declared().released() if model.dataset == build.PRIVATE] == []
    assert not [path for path in written if path.name.startswith(f"{build.PRIVATE}.")]
    assert contracts.drift(every, tmp_path) == []
    with pytest.raises(staging.Refused, match="never released"):
        staging.stage(build.CURRENT, build.PRIVATE, attempts=lambda _source: (), root=owned()[0])


def test_the_private_dataset_is_built_alone():
    with pytest.raises(build.Unknown, match="built alone"):
        build.build([build.PRIVATE, "catalog"], root=scratch("riffle-alone-"))


def test_the_private_dataset_is_built_only_over_a_build_that_is_served():
    root = copied(catalog.STORE, "riffle-unserved-")

    with pytest.raises(build.NoInput, match="no build is served"):
        build.build([build.PRIVATE], root=root, clock=lambda: NOW)


def test_a_public_build_reads_none_of_the_owners_files():
    _root, made = golden()

    assert {capture.source for capture in made.inputs}.isdisjoint({"manabox", "lists"})
    assert {capture.source for capture in owned()[1].inputs} >= {"manabox", "lists"}
