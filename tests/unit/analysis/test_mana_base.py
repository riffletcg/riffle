import math
from fractions import Fraction

import pytest

from riffle.analysis import mana, run_record, running
from riffle.analysis.mana import Requirement
from riffle.analysis.mana_base import (
    Settings,
    analyse,
    best_split,
    calibration,
    chance,
    karsten_column,
    read,
    score,
    shortfall,
    threshold,
)
from riffle.lists import Card
from tests.build import support
from tests.unit.analysis import making
from tests.unit.analysis.making import kept, table


def land(name, makes, basic=True):
    kind = f"Basic Land — {name}" if basic else "Land"
    return Card(name, name, {"type": kind}, {"produced_mana": list(makes)})


def spell(name, cost):
    return Card(name, name, {"type": "Instant", "mana_cost": cost})


def searching(name, text, makes=""):
    """Make a land by its rules text and the mana the catalog says it makes."""
    return Card(
        name, name, {"type": "Land", "text": text}, {"produced_mana": list(makes)}
    )


DELTA = searching(
    "Polluted Delta",
    "{T}, Pay 1 life, Sacrifice Polluted Delta: Search your library for an Island or "
    "Swamp card, put it onto the battlefield, then shuffle.",
)
WILDS = searching(
    "Evolving Wilds",
    "{T}, Sacrifice Evolving Wilds: Search your library for a basic land card, put it "
    "onto the battlefield tapped, then shuffle.",
)
TOWER = searching(
    "Command Tower",
    "{T}: Add one mana of any color in your commander's color identity.",
    "WUBRG",
)
ORCHARD = searching(
    "Exotic Orchard",
    "{T}: Add one mana of any color that a land an opponent controls could produce.",
    "WUBRG",
)
POOL = searching(
    "Reflecting Pool",
    "{T}: Add one mana of any type that a land you control could produce.",
    "WUBRG",
)
GOND = searching(
    "Gond Gate",
    "Gates you control enter untapped.\n{T}: Add {C}.\n{T}: Add one mana of any color "
    "that a Gate you control could produce.",
    "WUBRGC",
)
VOLCANIC = Card(
    "Volcanic Island",
    "Volcanic Island",
    {"type": "Land — Island Mountain"},
    {"produced_mana": ["R", "U"]},
)


def deck(main, cards):
    return read(
        kept("test", main, format=None, cards={each.name: each for each in cards})
    )


def test_a_cost_reads_as_generic_mana_and_kinds_with_a_hybrid_pip_its_own_kind():
    assert mana.requirement("{1}{W/U}{G/P}{X}{W}") == Requirement(
        2, (("W", 1), ("W/U", 1))
    )
    assert mana.requirement("{1}{R} // {1}{U}") == Requirement(1, (("R", 1),))
    assert mana.requirement("{2/W}") is None


def test_one_land_of_the_colour_among_two_casts_a_one_drop_three_times_in_four():
    # Ten cards, a Mountain, a Plains, and eight spells; seven seen on turn one on the
    # play. P(Mountain seen) = 7/10, P(a land seen) = 1 - C(8,7)/C(10,7) = 14/15, so 3/4
    # given a land.
    cards = [land("Mountain", "R"), land("Plains", "W"), spell("Bolt", "{R}")]
    held = deck({"Mountain": 1, "Plains": 1, "Bolt": 8}, cards)

    found = chance(held, held.own, held.spells[0], Settings())

    assert (found.exact, found.value) == ("3/4", 0.75)


def test_a_hybrid_pip_is_paid_by_a_land_of_either_colour():
    cards = [land("Island", "U"), land("Plains", "W"), spell("Hybrid", "{W/U}")]
    held = deck({"Island": 1, "Plains": 1, "Hybrid": 8}, cards)

    assert chance(held, held.own, held.spells[0], Settings()).exact == "1/1"


def test_lands_fall_into_classes_and_a_land_making_no_colour_keeps_its_count():
    cards = [
        land("Plains", "W"),
        land("Tundra", "WU", basic=False),
        land("Wastes", "C"),
        spell("Bolt", "{R}"),
    ]

    held = deck({"Plains": 10, "Tundra": 2, "Wastes": 3, "Ghost": 1, "Bolt": 44}, cards)

    assert [
        (mana.label(each.makes), each.count, each.floor, each.cap)
        for each in held.classes
    ] == [
        ("W", 10, 0, None),
        ("WU", 2, 0, 4),
        ("C", 3, 3, 3),
    ]
    assert (held.cards, held.lands, held.left_out) == (
        60,
        15,
        (("Ghost", 1, "it matched no card"),),
    )


def test_a_free_spell_or_one_the_core_cannot_cost_is_left_out_and_none_scores_nothing():
    cards = [land("Plains", "W"), spell("Mite", "{2/W}"), spell("Ornithopter", "{0}")]
    held = deck({"Plains": 20, "Mite": 2, "Ornithopter": 3}, cards)

    assert held.left_out == (
        ("Mite", 2, "its cost has a pip the core's cost cannot hold"),
        ("Ornithopter", 3, "it costs nothing on curve"),
    )
    assert score(held, held.own, Settings()) == (0.0, 0.0)


def test_a_list_reads_the_column_of_karsten_s_tables_for_its_size():
    assert [karsten_column(cards) for cards in (40, 60, 80, 100, 75)] == [
        "40",
        "60",
        "80",
        "99",
        None,
    ]


def test_a_60_card_list_interpolates_between_the_land_columns_and_clamps_outside_them():
    # A one-drop asks 12, 14, and 15 sources at 20, 25, and 30 lands: 22 lands ask
    # 12 + 2 * 2/5 = 12.8, so 13; 27 ask 14 + 1 * 2/5 = 14.4, so 15.
    assert [threshold(1, 1, "60", lands) for lands in (17, 20, 22, 25, 27, 30, 33)] == [
        12,
        12,
        13,
        14,
        15,
        15,
        15,
    ]
    assert threshold(1, 1, "40", 22) == 9


def test_a_missing_cost_reads_the_nearest_cheaper_row_or_grows_past_the_largest():
    assert threshold(7, 1, "60", 25) == threshold(6, 1, "60", 25) == 9
    assert threshold(1, 2, "60", 25) == 21
    assert threshold(5, 5, "60", 25) == 24 + 2


def test_a_fetch_makes_the_colours_of_the_lands_in_the_list_it_can_find():
    # The Delta finds an Island card: Volcanic Island is one, so it makes blue and red.
    # Evolving Wilds finds only basics: the Mountains, so red.
    cards = [VOLCANIC, DELTA, WILDS, land("Mountain", "R"), spell("Bolt", "{R}")]
    held = deck(
        {"Volcanic Island": 4, "Polluted Delta": 4, "Evolving Wilds": 2, "Mountain": 10}
        | {"Bolt": 40},
        cards,
    )
    stranded = deck({"Polluted Delta": 4, "Mountain": 16, "Bolt": 40}, cards)
    fair = searching(
        "Inventors' Fair",
        "{4}, {T}, Sacrifice Inventors' Fair: Search your library for an artifact "
        "card, reveal it, put it into your hand, then shuffle.",
        "C",
    )

    assert [(mana.label(each.makes), each.count) for each in held.classes] == [
        ("UR", 8),
        ("R", 12),
    ]
    assert [
        (mana.label(each.makes), each.count, each.floor) for each in stranded.classes
    ] == [("none", 4, 4), ("R", 16, 0)]
    assert (mana.search(fair), mana.made(fair, [VOLCANIC], frozenset())) == (
        None,
        frozenset("C"),
    )


def test_command_tower_and_exotic_orchard_make_the_commander_s_colours_elsewhere_none():
    # Karsten counts Exotic Orchard in a pod as three-fourths of a source of any colour,
    # a whole source to the nearest land; against one opponent, none.
    commander = Card(
        "Captain",
        "Captain",
        {"type": "Legendary Creature — Human", "color_identity": ["u", "r"]},
    )
    cards = {
        each.name: each
        for each in (TOWER, ORCHARD, land("Island", "U"), spell("X", "{U}"))
    }
    main = {"Command Tower": 1, "Exotic Orchard": 1, "Island": 35, "X": 62}

    played = read(kept("tower", main, commander=[commander], cards=cards))
    elsewhere = read(kept("tower", main, format="vintage", cards=cards))

    assert [(mana.label(each.makes), each.count) for each in played.classes] == [
        ("UR", 2),
        ("U", 35),
    ]
    assert [
        (mana.label(each.makes), each.count, each.floor) for each in elsewhere.classes
    ] == [("none", 2, 2), ("U", 35, 0)]


def test_a_land_copying_your_lands_makes_no_colour_so_a_one_drop_needs_an_island():
    # A Reflecting Pool copies a colour another land in play makes, so only an Island
    # among the seven cards seen casts a blue one-drop: 8 Islands of the 20 lands.
    cards = [POOL, GOND, land("Island", "U"), land("Mountain", "R"), spell("Op", "{U}")]
    held = deck(
        {"Reflecting Pool": 4, "Gond Gate": 1, "Island": 8, "Mountain": 7, "Op": 40},
        cards,
    )

    found = chance(held, held.own, held.spells[0], Settings())

    assert [
        (mana.label(each.makes), each.count, each.floor) for each in held.classes
    ] == [("none", 4, 4), ("C", 1, 1), ("U", 8, 0), ("R", 7, 0)]
    assert Fraction(found.exact) == seen_one(60, 8, 7) / seen_one(60, 20, 7)


def test_the_shortfall_counts_each_colour_one_more_for_a_spell_of_two_and_together():
    # Bolt: 14 white sources asked, 10 held, 4 short a copy. Charm: 13 + 1 white asked,
    # 4 short a copy; 13 + 1 blue asked, 15 held; 21 + 1 of either asked, 25 held.
    cards = [
        land("Plains", "W"),
        land("Island", "U"),
        spell("Bolt", "{W}"),
        spell("Charm", "{W}{U}"),
    ]
    held = deck({"Plains": 10, "Island": 15, "Bolt": 4, "Charm": 4}, cards)

    assert shortfall(held, held.own, "60") == 4 * 4 + 4 * 4


def test_exact_thresholds_match_karsten_s_60_and_40_card_tables_but_for_the_one_drop():
    rows = {
        (column, value, pips): (karsten, exact)
        for column, value, pips, karsten, exact, _f, _d in calibration(Settings())
    }

    differ = {
        key: held for key, held in rows.items() if key[0] != "99" and held[0] != held[1]
    }

    assert differ == {("60/25", 1, 1): (14, 16), ("40", 1, 1): (9, 10)}


def seen_one(cards, sources, seen):
    """Return the chance of a source among so many cards seen from a deck."""
    return 1 - Fraction(math.comb(cards - sources, seen), math.comb(cards, seen))


@pytest.mark.parametrize(
    ("made", "split", "column", "seen"),
    [
        (making.izzet, [("UR", 4, 4), ("U", 9, None), ("R", 7, None)], "60", 7),
        (
            making.commander_izzet,
            [("UR", 1, 1), ("U", 18, None), ("R", 18, None)],
            "99",
            8,
        ),
    ],
)
def test_a_real_shaped_list_casts_its_one_drop_as_its_sources_among_the_cards_seen_say(
    made, split, column, seen
):
    # A one-drop given a land among the cards seen on turn one: a red source among them,
    # over a land among them. A Commander list draws on turn one, so it sees eight.
    held = read(made())
    bolt = next(spell for spell in held.spells if spell.name == "Lightning Bolt")
    red = sum(each.count for each in held.classes if "R" in each.makes)

    found = chance(held, held.own, bolt, Settings())
    report = analyse([held], Settings())

    assert [
        (mana.label(each.makes), each.count, each.cap) for each in held.classes
    ] == (split)
    assert (held.left_out, karsten_column(held.cards)) == ((), column)
    assert Fraction(found.exact) == seen_one(held.cards, red, seen) / seen_one(
        held.cards, held.lands, seen
    )
    lists = report.tables[0]
    row = dict(zip(lists.columns, lists.rows[0], strict=True))
    assert row["mean_best"] >= row["mean_now"] > 0
    assert row["karsten_shortfall_now"] is not None


def test_the_best_split_is_never_worse_than_the_list_s_and_search_matches_enumeration():
    cards = [
        land("Plains", "W"),
        land("Island", "U"),
        land("Tundra", "WU", basic=False),
        spell("Wrath", "{2}{W}{W}"),
        spell("Counter", "{U}{U}"),
        spell("Charm", "{W}{U}"),
    ]
    held = deck(
        {
            "Plains": 14,
            "Island": 8,
            "Tundra": 2,
            "Wrath": 12,
            "Counter": 12,
            "Charm": 12,
        },
        cards,
    )

    tried = best_split(held, Settings())
    searched = best_split(held, Settings(enumerate_up_to=0))

    assert tried.how == "enumerated" and searched.how == "searched"
    assert tried.mean > score(held, held.own, Settings())[0]
    assert (searched.counts, searched.mean) == (tried.counts, tried.mean)
    assert tried.counts[2] == 4


def test_a_run_on_the_owner_s_lists_writes_its_report_and_its_record_verifies(
    tmp_path,
):
    root, _built = support.owned()

    done = running.perform("mana-base", root=root, out=tmp_path / "out")

    readme = (done.folder / "README.md").read_text(encoding="utf-8")
    assert "## Decisions" in readme and "## Sources" in readme and "Karsten" in readme
    assert all(
        (done.folder / "tables" / f"{chart.table}.csv").is_file()
        for chart in done.report.charts
    )
    assert [row["list"] for row in table(done, "lists")] == ["decks/burn"]
    assert run_record.verify(done.folder, done.run_id) == []


def test_a_run_on_a_real_shaped_list_scores_every_spell_and_compares_it_with_karsten(
    tmp_path,
):
    making.izzet_note(tmp_path / "lists")

    done = making.perform("mana-base", tmp_path / "lists", tmp_path / "out")

    (row,) = table(done, "lists")
    held = read(making.izzet())
    mean, least = score(held, held.own, Settings())
    assert [row[column] for column in ("cards", "lands", "spells", "left_out")] == [
        "60",
        "20",
        "40",
        "0",
    ]
    assert (row["mean_now"], row["least_now"]) == (f"{mean:.6g}", f"{least:.6g}")
    assert row["karsten_column"] == "60"
    assert int(row["karsten_shortfall_now"]) == shortfall(held, held.own, "60")
    assert len(table(done, "spells")) == len(held.spells) == 10
