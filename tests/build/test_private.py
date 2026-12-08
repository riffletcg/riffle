"""The owner's private dataset, built from his exports and lists and never released."""

import json
from datetime import date, datetime
from decimal import Decimal

import pytest

from riffle import build, collection
from riffle.build import contracts, identity, ledger, loading, project
from riffle.releases import staging
from tests.build import catalog, owner
from tests.build.support import copied, golden, owned, printing, rows, scratch, table
from tests.providers.support import NOW

BOLT = printing("bolt/tst")
SOL_RING = identity.derive("scryfall", catalog.SOL_RING_ALPHA)


def private(kept: str, **having) -> list[dict]:
    return table(owned()[0], build.PRIVATE, kept, **having)


def held() -> dict[tuple, int]:
    """Return each lot's copies now, by its printing, finish, and binder's name."""
    root, _made = owned()
    places = {row["location_id"]: row["name"] for row in private("locations")}
    return {
        (each.product_id, each.finish, places.get(each.location_id)): each.qty
        for each in collection.holdings(root=root)
    }


def test_each_lot_holds_what_the_newest_export_says_and_an_unknown_card_keeps_a_note():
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


def test_the_first_export_opens_the_books_and_each_later_change_is_a_transaction():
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


def test_every_transaction_holds_to_the_cores_ledger_rule():
    root, _made = owned()

    found = collection.gains(root=root)

    assert found.problems == []


def test_a_copy_bought_costs_its_price_against_the_counterparty_and_a_move_no_money():
    root, _made = owned()
    lines = {each.kind: each.lines for each in collection.ledger(root=root)}

    bought = [
        (line.account, line.qty, line.amount, line.currency)
        for line in lines["acquire"]
    ]
    moved = [
        (line.amount, line.currency, line.acquired_on) for line in lines["transfer"]
    ]

    assert bought == [
        (collection.INVENTORY, 1, Decimal(2000), "USD"),
        ("unknown_source", None, Decimal(-2000), "USD"),
    ]
    assert moved == [(None, None, None), (None, None, None)]


def test_a_day_that_buys_priced_copies_and_moves_others_is_split_and_marked_inferred(
    tmp_path,
):
    # Two exports on the first day, the later read alone; on the second, one Bolt leaves
    # the Trade binder and three, bought at 2.50 each, come into Keep: one moved, two
    # bought. Times are naive, as a build keeps them.
    early, first, second = (
        datetime(2026, 12, day, hour)  # noqa: DTZ001
        for day, hour in ((1, 10), (1, 20), (2, 20))
    )
    exports = [
        (early, "Trade", 1, None),
        (first, "Trade", 2, None),
        (second, "Trade", 1, None),
        (second, "Keep", 3, Decimal("2.50")),
    ]
    database = tmp_path / "ledger.duckdb"
    with loading.prepared(database) as held:
        held.execute(
            "create table stg_manabox__collection__v1 (capture_stamp timestamp, "
            "capture_sha256 varchar, name varchar, binder varchar, binder_type "
            "varchar, set_code varchar, collector_number varchar, finish varchar, qty "
            "integer, scryfall_id varchar, purchase_price decimal(18, 6), "
            "purchase_currency varchar, condition varchar, lang varchar)"
        )
        held.executemany(
            "insert into stg_manabox__collection__v1 values (?, ?, 'Lightning Bolt', "
            "?, 'binder', 'tst', '10', 'nonfoil', ?, ?, ?, ?, 'near_mint', 'en')",
            [
                [stamp, stamp.isoformat(), binder, qty, BOLT, price, price and "USD"]
                for stamp, binder, qty, price in exports
            ],
        )
    project.run(
        tmp_path / "dbt",
        database,
        {},
        project.Chosen(
            (
                "int_private__lots",
                "int_private__changes",
                "ledger_transactions",
                "ledger_entries",
            )
        ),
    )
    with loading.connect(database) as held:
        made = held.sql(
            "select kind, inferred, account_id, amount, qty, basis_home, rate, "
            "rate_source, rate_date from ledger_transactions join ledger_entries using "
            "(transaction_id) order by kind, line"
        ).fetchall()
        given = ledger.records(
            held.sql("select * from ledger_transactions").to_arrow_table().to_pylist(),
            held.sql("select * from ledger_entries").to_arrow_table().to_pylist(),
        )

    inventory = identity.derive("owner_account", "inventory")
    assert [(kind, inferred, qty) for kind, inferred, _a, _m, qty, *_v in made] == [
        ("acquire", True, 2),
        ("acquire", True, None),
        ("opening_balance", False, 2),
        ("opening_balance", False, None),
        ("transfer", True, 1),
        ("transfer", True, -1),
    ]
    assert made[0][2:4] == (inventory, Decimal(5))
    assert made[1][3] == Decimal(-5)
    assert made[0][5:] == (Decimal(5), Decimal(1), "same currency", date(2026, 12, 2))
    assert {row[3] for row in made[4:]} == {None}
    # The core is given the mark with each transaction.
    sent = sorted((json.loads(each.record) for each in given), key=lambda r: r["kind"])
    assert [(each["kind"], each["inferred"]) for each in sent] == [
        ("acquire", True),
        ("opening_balance", False),
        ("transfer", True),
    ]


def test_the_copy_sold_comes_from_the_opening_balance_and_unknown_money_makes_no_gain():
    root, _made = owned()

    found = collection.gains(root=root)

    (sold,) = found.lots
    assert (sold.quantity, sold.acquired_on, sold.disposed_on) == (
        1,
        catalog.FIRST.date().isoformat(),
        catalog.SECOND.date().isoformat(),
    )
    assert (sold.cost, sold.proceeds, sold.gain, found.totals) == (None, None, None, [])


def test_holdings_are_valued_at_the_newest_lowest_sell_price_in_one_currency():
    root, _made = owned()
    prices = table(root, "market", "prices")

    valued = collection.value(collection.holdings(root=root), prices, "USD")

    worth = {
        (each.holding.product_id, each.holding.finish): each.worth
        for each in valued.lots
    }
    # Card Kingdom's excellent copy, at 1.19, is the lowest of the day's prices in
    # dollars.
    assert worth[(BOLT, "nonfoil")] == Decimal("1.19") * 3
    assert worth[(SOL_RING, "nonfoil")] == Decimal("2499.99")
    assert [each.note for each in valued.unpriced] == ["Mystery Card XXX 1"]
    assert valued.total == sum(value for value in worth.values() if value is not None)


def test_a_list_file_is_one_list_with_a_version_for_each_time_it_changed():
    (deck,) = private("lists")
    versions = sorted(
        (row["version"], row["parent_version"]) for row in private("list_versions")
    )

    assert (deck["path"], deck["current_version"], deck["visibility"]) == (
        owner.DECK,
        2,
        "private",
    )
    assert versions == [(1, None), (2, 1)]


def test_each_line_of_a_list_is_resolved_through_the_cores_list_reader():
    cards = {
        row["item_id"]: row["name"]
        for row in rows(golden()[0], "items", collectible=True)
    }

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
    assert [
        model for model in build.declared().released() if model.dataset == build.PRIVATE
    ] == []
    assert not [path for path in written if path.name.startswith(f"{build.PRIVATE}.")]
    assert contracts.drift(every, tmp_path) == []
    with pytest.raises(staging.Refused, match="never released"):
        staging.stage(
            build.CURRENT, build.PRIVATE, attempts=lambda _source: (), root=owned()[0]
        )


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
