"""Core and flex: the cards every list of a deck plays, half play, and any one plays."""

from collections import Counter

from riffle.analysis import core_flex
from tests.unit.analysis.making import note, perform, table

GISELA = "Commander\n1 Gisela, the Broken Blade\n\nDeck\n"


def test_three_lists_give_their_every_core_and_union_by_copies():
    lists = [
        Counter({"Bolt": 4, "Ring": 1, "Ice": 1}),
        Counter({"Bolt": 4, "Ring": 1}),
        Counter({"Bolt": 2, "Command": 2}),
    ]
    found = core_flex.core_and_flex(lists)
    assert found.every == Counter({"Bolt": 2})
    assert found.core == Counter({"Bolt": 4, "Ring": 1})
    assert found.union == Counter({"Bolt": 4, "Ring": 1, "Ice": 1, "Command": 2})


def test_the_analysis_reads_each_deck_of_three_lists_and_names_a_deck_of_fewer(
    tmp_path,
):
    for name, body in {
        "a": "4 Lightning Bolt\n1 Sol Ring\n1 Fire // Ice\n20 Plains",
        "b": "4 Lightning Bolt\n1 Sol Ring",
        "c": "2 Lightning Bolt\n2 Krenko's Command",
    }.items():
        note(tmp_path / "lists", name, GISELA + body)
    note(tmp_path / "lists", "burn", "4 Lightning Bolt", format="modern")
    done = perform("core-and-flex", tmp_path / "lists", tmp_path / "out")
    decks = table(done, "decks")
    assert [
        (row["lists"], row["in every list"], row["in the core"], row["in any list"])
        for row in decks
    ] == [("3", "2", "5", "8")]
    cards = {
        row["card"]: (row["in every list"], row["in the core"], row["in any list"])
        for row in table(done, "cards")
    }
    assert cards["Lightning Bolt"] == ("2", "4", "4") and cards["Fire // Ice"] == (
        "0",
        "0",
        "1",
    )
    assert "Plains" not in cards
    assert any(
        "burn" in line and "fewer than 3" in line for line in done.report.summary
    )
