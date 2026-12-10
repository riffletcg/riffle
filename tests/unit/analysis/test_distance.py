"""Distance: pair swaps and rarity-weighted distances, and each format's chance line."""

import pytest

from riffle.analysis import running
from tests.unit.analysis.making import note, perform, table

LISTS = {
    "bolts": "4 Lightning Bolt\n1 Sol Ring\n1 Fire // Ice",
    "bolts-again": "4 Lightning Bolt\n1 Sol Ring\n1 Krenko's Command",
    "captains": "4 Inspiring Captain\n2 Delver of Secrets\n1 Black Lotus",
}


def test_every_pair_has_both_numbers_and_the_format_its_chance_line(tmp_path):
    for name, body in LISTS.items():
        note(tmp_path / "lists", name, body, format="vintage")
    done = perform("distance", tmp_path / "lists", tmp_path / "out", {"draws": "50"})
    pairs = {(row["list"], row["other"]): row for row in table(done, "pairs")}
    assert (
        pairs["bolts", "bolts-again"]["swaps"] == "1"
        and pairs["bolts", "captains"]["swaps"] == "7"
    )
    assert (
        0
        < float(pairs["bolts", "bolts-again"]["rarity distance"])
        < float(pairs["bolts", "captains"]["rarity distance"])
        == 1
    )
    (line,) = table(done, "populations")
    assert (
        line["format"] == "vintage"
        and line["lists"] == "3"
        and line["draws"] == "50"
        and line["chance line"]
    )
    assert (done.folder / "charts" / "chance.svg").is_file()


def test_the_same_seed_gives_the_same_tables_and_a_bad_quantile_is_refused(tmp_path):
    for name, body in LISTS.items():
        note(tmp_path / "lists", name, body, format="vintage")
    first = perform("distance", tmp_path / "lists", tmp_path / "one", {"draws": "30"})
    again = perform("distance", tmp_path / "lists", tmp_path / "two", {"draws": "30"})
    assert table(first, "pairs") == table(again, "pairs") and table(
        first, "populations"
    ) == table(again, "populations")
    with pytest.raises(running.Refused):
        perform("distance", tmp_path / "lists", tmp_path / "three", {"quantile": "1.5"})
