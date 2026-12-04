"""Legality: every list's verdict against a format, its problems in words, and each problem counted."""

from tests.unit.analysis.making import note, perform, table


def test_each_list_is_checked_against_its_own_format_and_never_called_legal_unchecked(tmp_path):
    note(tmp_path / "lists", "bolts", "4 Lightning Bolt", format="modern")
    note(tmp_path / "lists", "nowhere", "4 Lightning Bolt", format="no such format")
    done = perform("legality", tmp_path / "lists", tmp_path / "out")
    lists = {row["list"]: row for row in table(done, "lists")}
    assert lists["bolts"]["format"] == "modern" and lists["bolts"]["verdict"] == "not legal"
    assert "The main section holds 4 and needs at least 60." in lists["bolts"]["problems"]
    assert lists["nowhere"]["verdict"] == "not checked"
    counted = {row["code"]: row for row in table(done, "problems")}
    assert counted["check.section_too_small"]["lists"] == "1"
    assert counted["analysis.unknown_format"]["lists"] == "1"
    assert (done.folder / "charts" / "problems.svg").is_file()


def test_a_format_asked_for_checks_every_list_against_it(tmp_path):
    note(tmp_path / "lists", "bolts", "4 Lightning Bolt", format="modern")
    done = perform("legality", tmp_path / "lists", tmp_path / "out", {"format": "commander"})
    (row,) = table(done, "lists")
    assert row["format"] == "commander"
    assert "The list has 4 copies of “Lightning Bolt”, and the format allows 1." in row["problems"]
