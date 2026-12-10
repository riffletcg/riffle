"""riffle notes write: the owner's lists, cards, and formats as notes.

These are held to the command line's contract.
"""

import json

from tests.build.support import owned
from tests.cli.conftest import lines, riffle


def test_the_command_writes_the_notes_and_prints_one_document(tmp_path):
    root, _made = owned()

    result = riffle("notes", "write", tmp_path, "--data-dir", root, "--json")

    assert result.exit_code == 0, result.output
    said = json.loads(result.output)
    assert str(tmp_path / "decks" / "_generated" / "burn-data.md") in said["written"]
    assert said["pruned"] == [] and said["unread"] == []


def test_without_card_notes_the_command_writes_none(tmp_path):
    root, _made = owned()

    result = riffle("notes", "write", tmp_path, "--no-cards", "--data-dir", root)

    assert result.exit_code == 0, result.output
    assert not (tmp_path / "_generated" / "cards").exists()
    assert result.output.splitlines()[-1].startswith("wrote ")


def test_a_note_riffle_no_longer_makes_is_pruned_and_named(tmp_path):
    root, _made = owned()
    stale = tmp_path / "decks" / "_generated" / "gone-data.md"
    stale.parent.mkdir(parents=True)
    stale.write_text("an old list\n", encoding="utf-8")

    said = lines("notes", "write", tmp_path, "--no-cards", "--data-dir", root)

    assert f"pruned {stale}" in said and not stale.exists()


def test_a_note_that_could_not_be_read_ends_the_run_with_exit_3_naming_it(tmp_path):
    root, _made = owned()
    (tmp_path / "café.md").write_bytes("café\n".encode("latin-1"))

    result = riffle("notes", "write", tmp_path, "--data-dir", root)

    assert result.exit_code == 3
    assert f"{tmp_path / 'café.md'}: not UTF-8" in result.output


def test_a_build_that_is_not_kept_fails_with_exit_1(tmp_path):
    root, _made = owned()

    result = riffle(
        "notes", "write", tmp_path, "--build", "nonesuch", "--data-dir", root
    )

    assert result.exit_code == 1
    assert "nonesuch" in result.output
