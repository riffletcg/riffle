import statistics as standard
from dataclasses import asdict

import pytest

from riffle.analysis.statistics import (
    BOOTSTRAP,
    REPLICATES,
    Estimate,
    benjamini_hochberg,
    bootstrap,
    check_columns,
    rank,
    stream,
    wilson,
)


# The score intervals of Newcombe, "Two-sided confidence intervals for the single
# proportion", Statistics in Medicine 17, 1998, table I, and the last of them turned
# round.
@pytest.mark.parametrize(
    ("successes", "n", "low", "high"),
    [
        (81, 263, 0.2553, 0.3662),
        (15, 148, 0.0624, 0.1605),
        (1, 29, 0.0061, 0.1718),
        (28, 29, 0.8282, 0.9939),
    ],
)
def test_a_proportion_s_interval_matches_the_published_wilson_values(
    successes, n, low, high
):
    made = wilson(successes, n, "matches")
    assert (round(made.interval_low, 4), round(made.interval_high, 4)) == (low, high)
    assert (made.value, made.n, made.unit, made.method) == (
        successes / n,
        n,
        "matches",
        "wilson",
    )


def test_no_successes_and_all_successes_keep_an_interval_ending_exactly_at_the_edge():
    none, every = wilson(0, 20, "games"), wilson(20, 20, "games")
    assert (none.interval_low, round(none.interval_high, 4)) == (0.0, 0.1611)
    assert (round(every.interval_low, 4), every.interval_high) == (0.8389, 1.0)


def test_a_proportion_of_nothing_is_unknown_not_zero():
    made = wilson(0, 0, "packs")
    assert (made.value, made.interval_low, made.interval_high, made.n) == (
        None,
        None,
        None,
        0,
    )


def test_counts_that_cannot_be_and_an_estimate_without_its_unit_are_refused():
    for successes, n in [(3, 2), (-1, 5)]:
        with pytest.raises(ValueError, match="is not a count"):
            wilson(successes, n, "games")
    with pytest.raises(ValueError, match="names the unit"):
        wilson(1, 2, "")


def test_a_replicate_s_stream_keeps_its_draws_and_differs_by_index():
    draws = stream(7, 0)
    assert [draws.random() for _v in range(3)] == [
        0.4734280424127628,
        0.01846245101845334,
        0.6256347436885455,
    ]
    assert stream(7, 1).random() == 0.8372078853103532


def test_the_same_seed_gives_the_same_bootstrap_interval_and_another_seed_another():
    lists = list(range(100))
    first, again, other = (
        bootstrap(lists, standard.fmean, "lists", seed) for seed in (7, 7, 8)
    )
    assert first == again
    assert (first.interval_low, first.interval_high) != (
        other.interval_low,
        other.interval_high,
    )
    assert (first.value, first.n, first.unit, first.method) == (
        49.5,
        100,
        "lists",
        BOOTSTRAP,
    )
    # The mean of 0 to 99 has a standard error of 2.89, so its interval is near 43.8 to
    # 55.2.
    assert first.interval_low == pytest.approx(43.8, abs=0.5)
    assert first.interval_high == pytest.approx(55.2, abs=0.5)


def test_the_bootstrap_draws_whole_matches_never_the_games_inside_them():
    matches = [[1] * 9, [0], [1, 0, 1]]
    seen = []

    def game_win_rate(sample):
        seen.append(sample)
        return standard.fmean(game for match in sample for game in match)

    made = bootstrap(matches, game_win_rate, "matches", seed=3)
    assert made.n == 3 and made.value == 11 / 13
    assert len(seen) == REPLICATES + 1
    whole = {id(match) for match in matches}
    assert all(
        len(sample) == 3 and {id(match) for match in sample} <= whole for sample in seen
    )


def test_a_bootstrap_of_fewer_than_two_thousand_replicates_is_refused():
    with pytest.raises(ValueError, match="at least 2000 replicates"):
        bootstrap([1, 2, 3], standard.fmean, "lists", seed=1, replicates=1999)


def test_no_units_are_unknown_and_one_unit_has_a_value_without_an_interval():
    none = bootstrap([], standard.fmean, "events", seed=1)
    one = bootstrap([4.0], standard.fmean, "events", seed=1)
    assert (none.value, none.interval_low, none.interval_high, none.n) == (
        None,
        None,
        None,
        0,
    )
    assert (one.value, one.interval_low, one.interval_high, one.n) == (
        4.0,
        None,
        None,
        1,
    )


def test_ranking_by_the_lower_bound_puts_a_small_perfect_cell_below_a_large_good_one():
    cells = {
        "empty": wilson(0, 0, "matches"),
        "three of three": wilson(3, 3, "matches"),
        "eighty of a hundred": wilson(80, 100, "matches"),
    }
    assert rank(cells) == ["eighty of a hundred", "three of three", "empty"]


def test_a_small_cell_is_marked_as_too_few_and_keeps_its_rate_and_interval():
    cell = wilson(1, 4, "games")
    assert cell.few(below=30) and not wilson(10, 40, "games").few(below=30)
    assert cell.value == 0.25 and 0 < cell.interval_low < 0.25 < cell.interval_high < 1


def test_benjamini_and_hochberg_s_own_example_picks_out_its_first_four_cells():
    p_values = [0.0001, 0.0004, 0.0019, 0.0095, 0.0201, 0.0278, 0.0298, 0.0344, 0.0459]
    p_values += [0.3240, 0.4262, 0.5719, 0.6528, 0.7590, 1.0]
    adjusted = benjamini_hochberg(p_values)
    assert [value <= 0.05 for value in adjusted] == [True] * 4 + [False] * 11
    assert [round(value, 4) for value in adjusted[:5]] == [
        0.0015,
        0.003,
        0.0095,
        0.0356,
        0.0603,
    ]


def test_adjusted_values_come_back_in_the_order_the_cells_were_given():
    assert benjamini_hochberg([0.01, 0.04, 0.03, 0.005]) == [0.02, 0.04, 0.04, 0.02]
    assert benjamini_hochberg([]) == []


def test_a_table_of_estimates_without_its_sample_size_is_refused():
    columns = [
        "archetype",
        "share",
        "interval_low",
        "interval_high",
        "method",
        "method_version",
    ]
    with pytest.raises(ValueError, match="carries n;"):
        check_columns(columns)
    with pytest.raises(ValueError, match="carries interval_high, method;"):
        check_columns(["n", "share", "interval_low", "method_version"])
    check_columns([*columns, "n"])
    check_columns([*columns, "games"], sample="games")


def test_an_estimate_s_own_fields_are_the_columns_a_table_must_carry():
    check_columns(asdict(wilson(1, 2, "games")))
    check_columns(asdict(Estimate(0.5, 2, "lists", 0.1, 0.9, BOOTSTRAP)))
