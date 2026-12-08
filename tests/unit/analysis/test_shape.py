"""Shape: each list's curve and types beside it, and how far apart the shapes are."""

import pytest

from tests.unit.analysis.making import note, perform, table


def test_each_list_s_shape_is_shown_beside_it_with_the_distance_between_every_two(
    tmp_path,
):
    note(tmp_path / "lists", "bolts", "4 Lightning Bolt\n4 Mountain", format="modern")
    note(tmp_path / "lists", "rings", "4 Sol Ring\n4 Mountain", format="modern")
    note(
        tmp_path / "lists", "giants", "4 Bonecrusher Giant\n4 Mountain", format="modern"
    )
    done = perform("shape", tmp_path / "lists", tmp_path / "out")
    shapes = {row["list"]: row for row in table(done, "shapes")}
    assert (
        shapes["bolts"]["mana value 1"] == "1" and shapes["bolts"]["instant"] == "0.5"
    )
    assert shapes["bolts"]["land"] == "0.5" and shapes["giants"]["creature"] == "0.5"
    pairs = {
        (row["list"], row["other"]): float(row["shape distance"])
        for row in table(done, "pairs")
    }
    # Bolt and Sol Ring share a mana value and differ in type; the giant differs in
    # both.
    assert pairs["bolts", "rings"] == pytest.approx((0.5**2 * 2) ** 0.5)
    assert pairs["bolts", "giants"] > pairs["bolts", "rings"]
    assert (
        len(table(done, "spread")) == 3
        and (done.folder / "charts" / "spread.svg").is_file()
    )
