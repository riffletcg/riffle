"""riffle notes write: the owner's lists, cards, and formats as notes, under the command line's contract."""

import json

import typer
from typer.testing import CliRunner

from riffle.cli.notes import notes_write
from tests.build.support import owned

app = typer.Typer()
app.command()(notes_write)


def run(*args: str):
    return CliRunner().invoke(app, [str(each) for each in args])


def test_the_command_writes_the_notes_and_prints_one_document(tmp_path):
    root, _made = owned()

    result = run(tmp_path, "--data-dir", root, "--json")

    assert result.exit_code == 0, result.output
    said = json.loads(result.output)
    assert str(tmp_path / "decks" / "_generated" / "burn-data.md") in said["written"]
    assert said["pruned"] == [] and said["unread"] == []


def test_without_card_notes_the_command_writes_none(tmp_path):
    root, _made = owned()

    result = run(tmp_path, "--no-cards", "--data-dir", root)

    assert result.exit_code == 0, result.output
    assert not (tmp_path / "_generated" / "cards").exists()
    assert result.output.splitlines()[-1].startswith("wrote ")


def test_a_note_that_could_not_be_read_ends_the_run_with_exit_3_naming_it(tmp_path):
    root, _made = owned()
    (tmp_path / "café.md").write_bytes("café\n".encode("latin-1"))

    result = run(tmp_path, "--data-dir", root)

    assert result.exit_code == 3
    assert f"{tmp_path / 'café.md'}: not UTF-8" in result.output


def test_a_build_that_is_not_kept_fails_with_exit_1(tmp_path):
    root, _made = owned()

    result = run(tmp_path, "--build", "nonesuch", "--data-dir", root)

    assert result.exit_code == 1
    assert "nonesuch" in result.output
