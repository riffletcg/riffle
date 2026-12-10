"""The list measures: zones counted one way, metric distances, a seeded chance line."""

import random
from collections import Counter

import pytest

from riffle.analysis import measures, statistics
from tests.unit.analysis.making import card, kept, zone


def test_a_zone_leaves_every_basic_land_out_and_the_commander_out_of_the_main_deck():
    gisela = card(
        "Gisela, the Broken Blade", "Legendary Creature — Angel Horror", 4, ["w"]
    )
    held = kept(
        "angels",
        {"Plains": 10, "Snow-Covered Island": 2, "Wastes": 1, "Lightning Bolt": 4},
        commander=[gisela],
        sideboard={"Sol Ring": 1},
    )
    assert measures.counts(held) == Counter({"Lightning Bolt": 4})
    assert measures.counts(held, measures.SIDEBOARD) == Counter({"Sol Ring": 1})
    assert measures.hold(held).command == Counter({"Gisela, the Broken Blade": 1})
    assert measures.hold(held).identity == frozenset({"w"})


def test_a_four_of_against_a_two_of_is_two_swaps_and_half_alike():
    four, two = Counter({"Bolt": 4}), Counter({"Bolt": 2})
    assert measures.swaps(four, two) == 2
    assert measures.jaccard(four, two) == 0.5
    assert measures.jaccard(four, Counter()) is None


def test_a_commander_s_change_costs_its_stated_swaps():
    a = measures.hold(kept("a", {"Bolt": 1}, commander=[card("A", identity=["r"])]))
    b = measures.hold(kept("b", {"Ice": 1}, commander=[card("B", identity=["r"])]))
    assert measures.whole_swaps([a, b], 3) == [[0, 1 + 3], [1 + 3, 0]]
    assert measures.changes(measures.whole(a), measures.whole(b)) == (
        "1 Bolt; 1 commander: A",
        "1 Ice; 1 commander: B",
    )


def test_the_swaps_jaccard_rarity_and_shape_distances_are_metrics_on_random_lists():
    rng = random.Random(1)
    zones = [zone(rng) for _v in range(40)]
    weights = measures.rarity(zones)
    shapes = {
        id(each): measures.shape(
            kept(
                "x",
                each,
                cards={
                    name: card(
                        name,
                        rng.choice(["Instant", "Land", "Creature"]),
                        rng.randint(0, 9),
                    )
                    for name in each
                },
            )
        )
        for each in zones
    }

    def jaccard(a, b):
        return 0.0 if not a and not b else 1 - (measures.jaccard(a, b) or 0.0)

    distances = [
        measures.swaps,
        jaccard,
        lambda a, b: measures.rarity_distance(a, b, weights),
        lambda a, b: measures.shape_distance(shapes[id(a)], shapes[id(b)]),
    ]
    for distance in distances:
        for a, b, c in (rng.sample(zones, 3) for _v in range(300)):
            assert distance(a, a) == 0
            assert distance(a, b) == pytest.approx(distance(b, a))
            assert distance(a, c) <= distance(a, b) + distance(b, c) + 1e-12
            assert distance is distances[3] or (distance(a, b) == 0) == (a == b)


def test_a_rare_shared_card_brings_two_lists_nearer_than_a_staple_does():
    population = [Counter({"Staple": 1, f"Own {n}": 1}) for n in range(8)] + [
        Counter({"Rare": 1, "A": 1}),
        Counter({"Rare": 1, "B": 1}),
    ]
    weights = measures.rarity(population)
    rare = measures.rarity_distance(population[8], population[9], weights)
    staple = measures.rarity_distance(population[0], population[1], weights)
    assert rare < staple
    assert measures.jaccard(population[8], population[9]) == measures.jaccard(
        population[0], population[1]
    )


def test_a_shape_is_the_share_of_spells_at_each_mana_value_and_of_cards_of_each_type():
    cards = {
        "Bolt": card("Bolt", "Instant", 1),
        "Giant": card("Giant", "Creature — Giant // Instant — Adventure", 3),
        "Titan": card("Titan", "Creature — Giant", 9),
    }
    shaped = measures.shape(
        kept(
            "x",
            {"Bolt": 2, "Giant": 1, "Titan": 1, "Mountain": 4, "Unknown": 3},
            cards=cards,
        )
    )
    curve, types = (
        shaped[: measures.TOP + 1],
        dict(zip(measures.TYPES, shaped[measures.TOP + 1 :], strict=True)),
    )
    assert curve == (0, 0.5, 0, 0.25, 0, 0, 0, 0.25)
    assert (
        types["land"] == 0.5 and types["creature"] == 0.25 and types["instant"] == 0.25
    )
    assert len(shaped) == len(measures.SHAPE)


def test_shapes_of_different_lengths_are_refused_with_the_core_s_words():
    with pytest.raises(ValueError, match="b is 3, and it can be at most 2"):
        measures.shape_distance([0.5, 0.5], [0.5, 0.25, 0.25])


def test_the_chance_line_repeats_by_seed_and_keeps_list_sizes_and_each_card_s_lists():
    rng = random.Random(3)
    zones = [zone(rng) for _v in range(12)]
    first = measures.chance(zones, statistics.stream(5, 0), 50, 0.05)
    again = measures.chance(zones, statistics.stream(5, 0), 50, 0.05)
    assert first == again and first.line is not None
    assert (
        all(1 / 51 <= p <= 1 for p in first.p.values()) and len(first.p) == 12 * 11 // 2
    )
    rows = [set(range(n, n + 4)) for n in range(6)]
    sizes, lists = [len(row) for row in rows], Counter(e for row in rows for e in row)
    measures.curveball(rows, random.Random(9), 100)
    assert [len(row) for row in rows] == sizes and Counter(
        e for row in rows for e in row
    ) == lists


def test_lists_nearer_than_chance_have_a_small_p_value_and_one_list_has_no_line():
    rng = random.Random(4)
    zones = [Counter(rng.sample(NAMES_FAR, 8)) for _v in range(10)]
    zones += [Counter(zones[0]) + Counter({"Twin": 1})]
    found = measures.chance(zones, random.Random(8), 200, 0.05)
    assert found.p[0, 10] == pytest.approx(1 / 201)
    assert measures.chance(zones[:1], random.Random(8), 10, 0.05).line is None
    with pytest.raises(ValueError, match="the quantile is between 0 and 1"):
        measures.chance(zones, random.Random(8), 10, 1.0)


NAMES_FAR = [f"Far {n}" for n in range(60)]
