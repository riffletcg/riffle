"""Merge: the fewest bases that leave every list within r swaps of one.

The guarantees that follow are checked too.
"""

import itertools
import random

import pytest

from riffle.analysis import measures, merge
from tests.unit.analysis.making import note, perform, table, zone

GISELA = "Commander\n1 Gisela, the Broken Blade\n\nDeck\n"
BRUNA = "Commander\n1 Bruna, the Fading Light\n\nDeck\n"


def line(*at: int) -> list[list[int]]:
    """Return the swaps between points on a line, as far apart as their places."""
    return [[abs(x - y) for y in at] for x in at]


def test_points_on_a_line_take_the_fewest_bases_and_then_the_shortest_swap_lists():
    # Within 2 swaps, the one pair of bases that reaches every point is 2 and 8: 0 needs
    # 0 or 2, 10 needs 8, 9, or 10, and then 6 needs 8.
    bases = merge.merge(line(0, 2, 4, 6, 8, 9, 10), 2)
    assert bases == [1, 1, 1, 4, 4, 4, 4]
    assert merge.fewest(line(0, 2, 4, 6, 8, 9, 10), 2) == 2
    assert merge.merge(line(0, 1, 2), 1) == [1, 1, 1]


def test_the_merge_is_the_fewest_bases_on_random_lists_and_keeps_its_guarantees():
    rng = random.Random(2)
    for _v in range(25):
        zones = [zone(rng) for _v in range(rng.randint(2, 7))]
        swaps = measures.swap_table(zones)
        r = rng.randint(0, 6)
        bases = merge.merge(swaps, r)
        covers = [
            chosen
            for size in range(1, len(zones) + 1)
            for chosen in itertools.combinations(range(len(zones)), size)
            if all(any(swaps[x][b] <= r for b in chosen) for x in range(len(zones)))
        ]
        fewest = min(len(chosen) for chosen in covers)
        shortest = min(
            sum(min(swaps[x][b] for b in chosen) for x in range(len(zones)))
            for chosen in covers
            if len(chosen) == fewest
        )
        assert len(set(bases)) == fewest == merge.fewest(swaps, r)
        assert sum(swaps[x][b] for x, b in enumerate(bases)) == shortest
        for deck in merge.decks(swaps, bases):
            assert (
                max(swaps[x][deck.base] for x in deck.members) <= r
                and deck.widest <= 2 * r
            )


def test_a_broken_guarantee_is_an_error_and_never_a_merge():
    with pytest.raises(RuntimeError):
        merge.check(line(0, 5), [0, 0], 2)


def test_lists_merge_by_commander_or_across_commanders_of_one_colour_at_the_stated_cost(
    tmp_path,
):
    folder = tmp_path / "lists"
    note(folder, "a", GISELA + "4 Lightning Bolt\n1 Sol Ring\n1 Fire // Ice")
    note(folder, "b", GISELA + "4 Lightning Bolt\n1 Sol Ring\n1 Krenko's Command")
    note(folder, "c", BRUNA + "4 Lightning Bolt\n1 Sol Ring\n1 Fire // Ice")
    done = perform("merge", folder, tmp_path / "one", {"r": "1"})
    assert sorted((row["group"], row["lists"]) for row in table(done, "decks")) == [
        ("Bruna, the Fading Light", "1"),
        ("Gisela, the Broken Blade", "2"),
    ]
    (variant,) = table(done, "variants")
    assert variant["swaps"] == "1" and {variant["out"], variant["in"]} == {
        "1 Fire // Ice",
        "1 Krenko's Command",
    }
    colours = perform(
        "merge", folder, tmp_path / "two", {"r": "1", "group": "colours", "k": "1"}
    )
    assert [(row["group"], row["lists"]) for row in table(colours, "decks")] == [
        ("w", "3")
    ]
    learned = perform("merge", folder, tmp_path / "three")
    (population,) = table(learned, "populations")
    assert population["r"] and population["chance line"] and table(learned, "curve")
