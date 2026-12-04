from riffle.analysis import mana, run_record, running
from riffle.analysis.mana import Requirement
from riffle.analysis.mana_base import Settings, best_split, calibration, chance, read, score
from riffle.lists import Card
from tests.build import support
from tests.unit.analysis.making import kept, table


def land(name, makes, basic=True):
    kind = f"Basic Land — {name}" if basic else "Land"
    return Card(name, name, {"type": kind}, {"produced_mana": list(makes)})


def spell(name, cost):
    return Card(name, name, {"type": "Instant", "mana_cost": cost})


def deck(main, cards):
    return read(kept("test", main, format=None, cards={each.name: each for each in cards}))


def test_a_cost_is_read_into_generic_mana_and_kinds_with_a_hybrid_pip_as_a_kind_of_its_own():
    assert mana.requirement("{1}{W/U}{G/P}{X}{W}") == Requirement(2, (("W", 1), ("W/U", 1)))
    assert mana.requirement("{1}{R} // {1}{U}") == Requirement(1, (("R", 1),))
    assert mana.requirement("{2/W}") is None


def test_one_land_of_the_colour_among_two_casts_a_one_drop_three_times_in_four():
    # Ten cards, a Mountain, a Plains, and eight spells; seven seen on turn one on the play.
    # P(Mountain seen) = 7/10, P(a land seen) = 1 - C(8,7)/C(10,7) = 14/15, so 3/4 given a land.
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

    assert [(mana.label(each.makes), each.count, each.floor, each.cap) for each in held.classes] == [
        ("W", 10, 0, None),
        ("WU", 2, 0, 4),
        ("C", 3, 3, 3),
    ]
    assert (held.cards, held.lands, held.left_out) == (60, 15, (("Ghost", 1, "it matched no card"),))


def test_the_exact_thresholds_match_karsten_s_sixty_and_forty_card_tables_but_for_the_one_drop():
    rows = {
        (column, value, pips): (karsten, exact)
        for column, value, pips, karsten, exact, _f, _d in calibration(Settings())
    }

    differ = {key: held for key, held in rows.items() if key[0] != "99" and held[0] != held[1]}

    assert differ == {("60/25", 1, 1): (14, 16), ("40", 1, 1): (9, 10)}


def test_the_best_split_is_never_worse_than_the_list_s_own_and_the_search_finds_the_enumerated_best():
    cards = [
        land("Plains", "W"),
        land("Island", "U"),
        land("Tundra", "WU", basic=False),
        spell("Wrath", "{2}{W}{W}"),
        spell("Counter", "{U}{U}"),
        spell("Charm", "{W}{U}"),
    ]
    held = deck({"Plains": 14, "Island": 8, "Tundra": 2, "Wrath": 12, "Counter": 12, "Charm": 12}, cards)

    tried = best_split(held, Settings())
    searched = best_split(held, Settings(enumerate_up_to=0))

    assert tried.how == "enumerated" and searched.how == "searched"
    assert tried.mean > score(held, held.own, Settings())[0]
    assert (searched.counts, searched.mean) == (tried.counts, tried.mean)
    assert tried.counts[2] == 4


def test_a_run_on_the_owner_s_lists_writes_its_tables_charts_decisions_and_sources_and_its_record_verifies(
    tmp_path,
):
    root, _built = support.owned()

    done = running.perform("mana-base", root=root, out=tmp_path / "out")

    readme = (done.folder / "README.md").read_text(encoding="utf-8")
    assert "## Decisions" in readme and "## Sources" in readme and "Karsten" in readme
    assert all((done.folder / "tables" / f"{chart.table}.csv").is_file() for chart in done.report.charts)
    assert [row["list"] for row in table(done, "lists")] == ["decks/burn"]
    assert run_record.verify(done.folder, done.run_id) == []
