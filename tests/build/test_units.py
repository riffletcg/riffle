"""Components proof: Legion's data and a Warhammer 40,000 army in shared unit tables.

Legion's data is built into the shared unit tables, one Warhammer 40,000 army is written
into them by hand, and each list is priced and checked from those tables alone.

Both games' rows are made up in the shape their sources give, since no real data may be
fetched here; the proof shows the tables hold the shape, not that a publisher's numbers
do.
"""

import json
from datetime import date, datetime
from functools import cache
from pathlib import Path

import pyarrow as pa
import pyarrow.compute as pc
import pytest

from riffle import build
from riffle.build import contracts, identity
from tests.build import legion
from tests.build.support import copied
from tests.build.units import TABLES, price, tables
from tests.providers.support import NOW

PAPER = Path(__file__).with_name("wh40k.json")
JUNE = identity.derive("swl_edition", legion.JUNE.isoformat())
JANUARY = identity.derive("swl_edition", legion.JANUARY.isoformat())
TENTH = identity.derive("wh40k_edition", "10:2026-06-01")
SEEDED = {"item_id", "option_id", "context_id", "profile_id", "edition_id"}
MADE = {"first_seen", "last_seen", "retired_at", "updated_at"}

IMPERIAL = """Imperial Test

Commanders:
- Darth Vader, Dark Lord of the Sith (200): Force Choke (5), Saber Throw (5)
Corps:
- 2x Stormtroopers (70): DLT-19 Stormtrooper (20), Targeting Scopes (4)
- Snowtroopers (60): Flametrooper (20)
"""
# By hand, under the June document: Vader 190 + 5 + 5 = 200; each Stormtroopers 46 + 20
# + 4 = 70, two of them 140; Snowtroopers 40 + 20 = 60. In all, 400. Under January's,
# where the Stormtroopers cost 44 and the DLT-19 24, each is 72 and the army 404.
IMPERIAL_POINTS = (400, [200, 70, 60])

COMPANY = """Test Company

CHARACTERS
Captain (90 Points)
  • 1x Captain
  • Artificer Armour (10 Points)
BATTLELINE
Intercessor Squad (160 Points)
  • 1x Intercessor Sergeant
  • 9x Intercessor
  • 2x Astartes Grenade Launcher
Intercessor Squad (80 Points)
  • 1x Intercessor Sergeant
  • 4x Intercessor
OTHER DATASHEETS
Redemptor Dreadnought (210 Points)
  • 1x Redemptor Dreadnought
"""
# By hand: the Captain 80 and its enhancement 10, 90; ten Intercessors 160 and their
# grenade launchers nothing; five Intercessors 80; the Redemptor 210. In all, 540.
COMPANY_POINTS = (540, [90, 160, 80, 210])


@cache
def legion_tables() -> dict[str, pa.Table]:
    """Build the Legion store, and read the shared unit tables' Legion rows."""
    root = copied(legion.STORE, "riffle-legion-")
    made = build.build(root=root, clock=lambda: NOW)
    read = {name: build.read(made.id, "catalog", name, root=root) for name in TABLES}
    return {
        name: held.filter(pc.equal(held["game_id"], "swl"))
        for name, held in read.items()
    }


def _value(value, kind: pa.DataType):
    if value is None:
        return None
    if pa.types.is_date(kind):
        return date.fromisoformat(value)
    if pa.types.is_timestamp(kind):
        return datetime.fromisoformat(value)
    return value


@cache
def paper_tables() -> dict[str, pa.Table]:
    """Read the army hand-written into each table's contract, each seed made an id."""
    written = json.loads(PAPER.read_text(encoding="utf-8"))
    models = {model.name: model for model in build.declared().models}
    held = {}
    for name in TABLES:
        schema = contracts.schema(models[name])
        rows = []
        for row in written[name]:
            assert set(row) == set(schema.names) - MADE, (
                f"{name} has other columns than its contract"
            )
            filled = {
                key: identity.derive(*value.split(":", 1)) if key in SEEDED else value
                for key, value in row.items()
            }
            filled |= dict.fromkeys(MADE & set(schema.names), "2026-12-01T00:00:00") | (
                {"retired_at": None} if "retired_at" in schema.names else {}
            )
            for each in schema:
                assert each.nullable or filled[each.name] is not None, (
                    f"{name}.{each.name} is required"
                )
            rows.append(
                {each.name: _value(filled[each.name], each.type) for each in schema}
            )
        held[name] = pa.Table.from_pylist(rows, schema=schema)
    return held


def test_legion_fills_every_shared_unit_table():
    held = legion_tables()

    assert {name: held[name].num_rows for name in TABLES} == {
        "items": 10,
        "units": 4,
        "profiles": 16,
        "item_profiles": 18,
        "options": 20,
        "costs": 20,
        "rules_editions": 2,
    }


def test_a_weapon_two_units_carry_is_one_profile_under_each_edition():
    profiles = legion_tables()["profiles"].to_pylist()
    rifle = [row for row in profiles if row["name"] == legion.RIFLE["name"]]

    assert {row["edition_id"] for row in rifle} == {JANUARY, JUNE}
    assert len({row["profile_id"] for row in rifle}) == 1
    linked = [
        row
        for row in legion_tables()["item_profiles"].to_pylist()
        if row["profile_id"] == rifle[0]["profile_id"]
    ]
    assert len({row["item_id"] for row in linked}) == 2


def test_the_legion_store_passes_every_seed_check():
    root = copied(legion.STORE, "riffle-legion-checked-")

    made = build.build(root=root, clock=lambda: NOW)

    assert [
        each.test
        for each in made.quality["catalog"].findings
        if each.gate == "seeds_in_doubt"
    ] == []


def test_a_unit_is_priced_by_edition_and_a_later_document_keeps_an_earlier_one():
    costs = legion_tables()["costs"].to_pylist()
    troopers = identity.derive("swl_unit", "stormtroopers:none")

    said = {
        (row["edition_id"], row["models_min"]): row["amount"]
        for row in costs
        if row["item_id"] == troopers
    }

    assert said == {(JANUARY, 4): 44, (JUNE, 4): 46}


def test_the_legion_army_costs_what_it_was_worked_out_by_hand_to_cost_and_is_legal():
    priced = price(tables(legion_tables()), "swl", "standard", IMPERIAL, JUNE)

    assert (priced.total, priced.lines) == IMPERIAL_POINTS
    assert priced.problems == []


def test_the_same_army_under_the_earlier_edition_costs_what_that_document_says():
    priced = price(tables(legion_tables()), "swl", "standard", IMPERIAL, JANUARY)

    assert priced.total == 404


def test_a_forbidden_option_too_many_of_a_kind_or_another_faction_is_not_legal():
    wrong = IMPERIAL.replace(
        "Saber Throw (5)", "Saber Throw (5), Force Choke (5), Saber Throw (5)"
    ).replace(
        "Snowtroopers (60): Flametrooper (20)",
        "Snowtroopers (60): DLT-19 Stormtrooper (20)\n- Rebel Troopers (40)",
    )

    codes = sorted(
        code
        for code, _params in price(
            tables(legion_tables()), "swl", "standard", wrong, JUNE
        ).problems
    )

    assert codes == ["check.outside_identity", "option_not_allowed", "too_many_options"]


def test_the_paper_army_holds_in_the_shared_tables_contracts_without_a_column_more():
    held = paper_tables()

    assert {name: held[name].num_rows for name in TABLES} == {
        "items": 6,
        "units": 4,
        "profiles": 6,
        "item_profiles": 7,
        "options": 2,
        "costs": 7,
        "rules_editions": 1,
    }


def test_the_paper_army_costs_what_it_was_worked_out_by_hand_to_cost_and_is_legal():
    priced = price(tables(paper_tables()), "wh40k", "strike-force", COMPANY, TENTH)

    assert (priced.total, priced.lines) == COMPANY_POINTS
    assert priced.problems == []


@pytest.mark.parametrize(
    ("change", "code"),
    [
        (("  • 4x Intercessor\n", "  • 6x Intercessor\n"), "points_unknown"),
        (
            (
                "  • 2x Astartes Grenade Launcher\n",
                "  • 3x Astartes Grenade Launcher\n",
            ),
            "too_many_options",
        ),
        (
            (
                "OTHER DATASHEETS\n",
                "OTHER DATASHEETS\nMarneus Calgar (200 Points)\nMarneus Calgar (200 "
                "Points)\n",
            ),
            "check.too_many_copies",
        ),
    ],
)
def test_a_paper_army_off_its_sizes_options_or_copies_is_not_legal(change, code):
    text = COMPANY.replace(*change) if change else COMPANY

    codes = [
        found
        for found, _params in price(
            tables(paper_tables()), "wh40k", "strike-force", text, TENTH
        ).problems
    ]

    assert codes == ([code] if code else [])


def test_a_paper_army_over_its_points_is_not_legal():
    text = COMPANY.replace(
        "Redemptor Dreadnought (210 Points)\n  • 1x Redemptor Dreadnought\n",
        "4x Redemptor Dreadnought\n" * 2,
    )

    priced = price(tables(paper_tables()), "wh40k", "strike-force", text, TENTH)

    assert ("too_many_points", {"total": 2010, "max": 2000}) in priced.problems
