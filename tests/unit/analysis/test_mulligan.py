import math

import pytest

from riffle.analysis import mana, run_record, running
from riffle.analysis.mulligan import (
    REFERENCE,
    Rules,
    Value,
    check,
    karsten_bottom,
    keep_value,
    read,
    solve,
)
from riffle.lists import Card
from tests.build import support
from tests.unit.analysis import making
from tests.unit.analysis.making import kept, table

PLAY = Rules.of(commander=False, on_the_play=True)


def test_a_hand_that_curves_out_spends_its_mana_and_keeps_a_share_of_what_it_holds():
    # A land, a one-drop, and a two-drop, on the play: turn one spends 1; turn two draws
    # the only card left, a land, and spends 2; nothing is held.
    assert (
        keep_value((1, 1, 1, 0, 0), (1, 0, 0, 0, 0), False, Value(turns=2, hold=0.25))
        == 3.0
    )
    # Over one turn the two-drop is still held: 1 + 0.25 * 2.
    assert (
        keep_value((1, 1, 1, 0, 0), (1, 0, 0, 0, 0), False, Value(turns=1, hold=0.25))
        == 1.5
    )


def dealt(counts, lands):
    """Return the chance a seven from a deck of these counts holds so many lands."""
    held, cards = counts[0], sum(counts)
    return sum(
        math.comb(held, n) * math.comb(cards - held, mana.HAND - n) for n in lands
    ) / math.comb(cards, mana.HAND)


@pytest.mark.parametrize(
    ("made", "counts", "sent_back"),
    [
        (making.izzet, (20, 20, 12, 4, 4), (0, 1, 6, 7)),
        (making.commander_izzet, (37, 32, 18, 6, 6), (0, 1, 2, 6, 7)),
    ],
)
def test_karsten_s_rule_sends_back_the_first_seven_his_lands_say_and_a_free_two_lander(
    made, counts, sent_back
):
    deck = read(made())
    rules = Rules.of(deck.commander, on_the_play=True)

    solved = solve(deck.counts, rules, Value())

    assert (deck.counts, deck.left_out) == (counts, 0)
    assert solved.rate_karsten == pytest.approx(dealt(counts, sent_back))
    assert solved.exact[0] >= max(solved.karsten, solved.never)


def test_karsten_s_rule_bottoms_the_costliest_spell_and_a_land_when_spells_are_few():
    assert karsten_bottom((3, 1, 1, 1, 1), 1) == (0, 0, 0, 0, 1)
    assert karsten_bottom((5, 1, 1, 0, 0), 1) == (1, 0, 0, 0, 0)


def test_the_sixty_card_midrange_deck_of_24_lands_is_worth_15_77_and_beats_both_rules():
    solved = solve(REFERENCE[1], PLAY, Value())

    assert round(solved.exact[0], 2) == 15.77
    assert solved.exact[0] >= solved.karsten and solved.exact[0] >= solved.never


def test_the_monte_carlo_of_the_best_policy_is_within_three_standard_errors_of_exact():
    solved = solve(REFERENCE[1], PLAY, Value())

    mean, error = check(
        REFERENCE[1], PLAY, Value(), solved, seed=7, first=0, games=4000
    )

    assert abs(mean - solved.exact[0]) <= 3 * error


def test_a_free_first_mulligan_is_worth_at_least_the_draw_without_it():
    deck = (38, 6, 20, 20, 15)

    free = solve(deck, Rules.of(commander=True, on_the_play=True), Value()).exact[0]
    drawing = solve(deck, Rules.of(commander=False, on_the_play=False), Value()).exact[
        0
    ]

    assert free > drawing


def test_a_commander_list_is_read_by_kind_with_costly_spells_capped_at_four():
    cards = {
        "Forest": Card("Forest", "Forest", {"type": "Basic Land — Forest"}),
        "Hydra": Card("Hydra", "Hydra", {"type": "Creature", "mana_cost": "{5}{G}{G}"}),
        "Fire // Ice": Card(
            "Fire // Ice",
            "Fire // Ice",
            {"type": "Instant // Instant", "mana_cost": "{1}{R} // {1}{U}"},
        ),
    }

    deck = read(
        kept(
            "test",
            {"Forest": 36, "Hydra": 1, "Fire // Ice": 1, "Ghost": 1},
            cards=cards,
        )
    )

    assert (deck.counts, deck.commander, deck.left_out) == ((36, 0, 1, 0, 1), True, 1)


def test_an_owner_run_writes_tables_charts_decisions_sources_and_a_record_that_verifies(
    tmp_path,
):
    root, _built = support.owned()

    done = running.perform(
        "mulligan",
        root=root,
        out=tmp_path / "out",
        seed=7,
        parameters={"games": "2000"},
    )

    readme = (done.folder / "README.md").read_text(encoding="utf-8")
    assert "## Decisions" in readme and "## Sources" in readme and "Karsten" in readme
    assert all(
        (done.folder / "tables" / f"{chart.table}.csv").is_file()
        for chart in done.report.charts
    )
    assert [row["list"] for row in table(done, "lists")] == [REFERENCE[0], "decks/burn"]
    assert all(row["within_three_errors"] == "True" for row in table(done, "check"))
    assert run_record.verify(done.folder, done.run_id) == []


def test_a_run_on_a_real_shaped_list_solves_it_and_checks_it_within_three_errors(
    tmp_path,
):
    making.izzet_note(tmp_path / "lists")

    done = making.perform(
        "mulligan", tmp_path / "lists", tmp_path / "out", {"games": "2000"}
    )

    (row,) = (row for row in table(done, "lists") if row["format"] == "legacy")
    solved = solve(read(making.izzet()).counts, PLAY, Value())
    assert [
        row[kind] for kind in ("lands", "spells_1", "spells_4_plus", "left_out")
    ] == [
        "20",
        "20",
        "4",
        "0",
    ]
    assert (row["exact"], row["mulligan_rate_karsten"]) == (
        f"{solved.exact[0]:.6g}",
        f"{solved.rate_karsten:.6g}",
    )
    assert all(each["within_three_errors"] == "True" for each in table(done, "check"))
