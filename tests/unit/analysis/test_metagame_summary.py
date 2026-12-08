"""Metagame: each card's and archetype's share of a format's published lists.

Each share comes with its interval.
"""

from riffle.analysis import metagame_summary as metagame
from riffle.analysis import run_record, running
from tests.build import support
from tests.unit.analysis.making import kept, table


def test_each_card_s_share_of_a_format_has_an_interval_and_ranks_by_its_lower_bound():
    lists = [
        kept("one", {"Bolt": 4, "Guide": 4}, format="modern"),
        kept("two", {"Bolt": 4}, format="modern"),
        kept("three", {"Bolt": 2, "Ring": 1}, format="modern"),
        kept("four", {"Ring": 1}, format="legacy"),
    ]
    found = metagame.cards(lists)
    modern = found["modern"]
    assert list(modern) == ["Bolt", "Guide", "Ring"]
    assert (modern["Bolt"].value, modern["Bolt"].n, modern["Bolt"].unit) == (
        1.0,
        3,
        "lists",
    )
    assert modern["Bolt"].interval_low < 1.0 and found["legacy"]["Ring"].n == 1


def test_the_run_shares_cards_and_archetypes_of_the_published_lists(tmp_path):
    root, _built = support.owned()
    done = running.perform(
        "metagame", root=root, source=running.PUBLISHED, seed=7, out=tmp_path / "out"
    )
    assert run_record.verify(done.folder, done.run_id) == []
    cards = [row for row in table(done, "cards") if row["format"] == "modern"]
    assert cards and all(row["too few"] == "True" for row in cards)
    lows = [float(row["interval_low"]) for row in cards]
    assert lows == sorted(lows, reverse=True)
    archetypes = {
        row["archetype"]: row
        for row in table(done, "archetypes")
        if row["format"] == "modern"
    }
    assert "Burn" in archetypes and archetypes["Burn"]["method"] == "wilson"
    assert (done.folder / "charts" / "cards-modern.svg").is_file()
