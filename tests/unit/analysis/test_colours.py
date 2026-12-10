"""Colours: each list's colour identity and coloured pips, in the game's own order."""

import pytest

from riffle.analysis import colours
from tests.unit.analysis.making import note, perform, table


def test_a_hybrid_pip_is_split_and_a_phyrexian_or_two_generic_pip_is_its_colour():
    assert colours.pips("{2}{W/U}{R/P}{2/G}{B}{X}{C}") == {
        "W": 0.5,
        "U": 0.5,
        "R": 1.0,
        "G": 1.0,
        "B": 1.0,
    }


def test_each_list_s_colours_are_in_the_game_s_order_and_its_sideboard_is_left_out(
    tmp_path,
):
    body = "4 Lightning Bolt\n1 Fire // Ice\n\nSideboard\n3 Fire // Ice"
    note(tmp_path / "lists", "burn", body, format="modern")
    done = perform("colours", tmp_path / "lists", tmp_path / "out")
    (row,) = table(done, "lists")
    # Blue comes before red in the game's order, though not in the alphabet's.
    assert row["identity"] == "UR" and row["coloured pips"] == "6"
    assert float(row["R"]) == pytest.approx(5 / 6, abs=1e-5) and float(
        row["U"]
    ) == pytest.approx(1 / 6, abs=1e-5)
    played = {each["colour"]: each["lists"] for each in table(done, "colours")}
    assert (
        list(played) == ["W", "U", "B", "R", "G"]
        and played["R"] == "1"
        and played["W"] == "0"
    )
    assert (done.folder / "charts" / "colours.svg").is_file()
