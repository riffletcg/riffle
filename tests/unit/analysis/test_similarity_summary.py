"""Similarity: the lists most like each chosen one.

They are ranked by swaps, then the Jaccard index, then name.
"""

from riffle.analysis import measures, similarity_summary
from tests.unit.analysis.making import card, kept, note, perform, table

GISELA = "Commander\n1 Gisela, the Broken Blade\n\nDeck\n"
BRUNA = "Commander\n1 Bruna, the Fading Light\n\nDeck\n"
VALKI = "Commander\n1 Valki, God of Lies\n\nDeck\n"
MAIN = "4 Lightning Bolt\n1 Sol Ring\n"


def test_the_nearest_sort_by_swaps_jaccard_and_name_and_keep_to_the_format_and_colours(
    tmp_path,
):
    folder = tmp_path / "lists"
    note(folder, "a", GISELA + MAIN + "1 Fire // Ice")
    note(folder, "b", GISELA + MAIN + "1 Krenko's Command\n\nSideboard\n1 Black Lotus")
    note(folder, "f", GISELA + MAIN + "1 Krenko's Command")
    note(folder, "c", BRUNA + MAIN + "1 Fire // Ice\n1 Black Lotus")
    note(folder, "d", VALKI + MAIN + "1 Fire // Ice")
    note(folder, "e", MAIN + "1 Fire // Ice", format="modern")
    done = perform("similarity", folder, tmp_path / "out", {"limit": "3"}, names=["a"])
    rows = [
        (row["other"], row["swaps"], row["Jaccard"], row["sideboard swaps"])
        for row in table(done, "nearest")
    ]
    assert rows == [
        ("c", "1", "0.857143", ""),
        ("b", "1", "0.714286", "1"),
        ("f", "1", "0.714286", ""),
    ]


def test_a_list_with_no_format_or_known_commander_is_compared_widely_not_with_itself():
    unknown = measures.hold(kept("unknown", {"Bolt": 1}, commander=[]))
    lists = [
        measures.hold(kept("red", {"Bolt": 1}, commander=[card("R", identity=["r"])])),
        measures.hold(kept("modern", {"Bolt": 2}, format="modern")),
        unknown,
    ]
    loose = measures.hold(kept("loose", {"Bolt": 1}, format=None))
    assert [row[1] for row in similarity_summary.nearest(loose, lists, 10)] == [
        "red",
        "unknown",
        "modern",
    ]
    assert [row[1] for row in similarity_summary.nearest(unknown, lists, 10)] == ["red"]
    assert similarity_summary.nearest(lists[1], lists, 10) == []
