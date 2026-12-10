"""Test the command line's contract.

One data directory, one config reader, and an error a person can act on in one line with
the contract's exit code, never a traceback.
"""

from pathlib import Path

import pytest
import typer
from typer.main import get_command

from riffle import config
from riffle.cli import app
from riffle.cli._contract import one_of, walk
from riffle.common import files
from riffle.export import formats
from riffle.ingest.mtgo import storage
from riffle.jobs import cutover
from tests.cli.conftest import lines, riffle


def said_once(*args: object, code: int) -> str:
    """Return riffle's one line for these arguments, once it has exited with `code`."""
    result = riffle(*args)
    assert result.exit_code == code, result.output
    assert (
        "Traceback" not in result.output
        and len(result.output.strip().splitlines()) == 1
    ), result.output
    return result.output.strip()


def refused(*args: object) -> str:
    """Return the error riffle gives for arguments it can't take, which exits 2."""
    result = riffle(*args)
    assert result.exit_code == 2, result.output
    assert "Traceback" not in result.output
    return " ".join(result.output.split())


def test_riffle_data_names_the_data_directory_for_the_earlier_commands_and_the_jobs(
    tmp_path, monkeypatch, folder
):
    store = tmp_path / "store"
    monkeypatch.setenv(files.DATA_ENV, str(store))

    assert config.data_dir() == files.data_dir() == store
    assert config.load().arena_list.is_relative_to(store)
    assert any(
        line.split() == ["data", str(store)]
        for line in lines("init", "--vault", folder)
    )
    beat = store / "jobs" / "heartbeat.json"
    assert lines("jobs", "heartbeat", code=3)[0].endswith(f"written to {beat}")
    elsewhere = tmp_path / "elsewhere"
    assert lines("jobs", "heartbeat", "--data-dir", elsewhere, code=3)[0].endswith(
        f"written to {elsewhere / 'jobs' / 'heartbeat.json'}"
    )


@pytest.fixture
def folder(tmp_path) -> Path:
    """A folder that exists, for the vault."""
    path = tmp_path / "notes"
    path.mkdir()
    return path


@pytest.mark.parametrize("command", [["decks"], ["jobs", "snapshot"]])
def test_a_config_not_in_toml_ends_any_command_in_one_line_naming_the_file_and_line(
    command,
):
    config.config_path().write_text('vault = "~/vault"\nnotes = \n', encoding="utf-8")

    said = said_once(*command, code=1)

    assert (
        said.startswith(f"{config.tilde(config.config_path())} is not TOML")
        and "line 2" in said
    )


def test_a_section_that_is_not_a_table_is_named(tmp_path):
    config.config_path().write_text('jobs = "every day"\n', encoding="utf-8")

    with pytest.raises(
        config.BadConfig, match=r"jobs in .* is 'every day', not a table"
    ):
        config.section("jobs")
    assert config.section("release") == {}


def test_a_notes_setting_that_is_not_a_folder_is_named_and_the_default_used():
    config.config_path().write_text('vault = "~/vault"\nnotes = 3\n', encoding="utf-8")

    held = config.load()

    assert held.vault and held.notes == held.vault / config.NOTES
    [said] = held.unread
    assert (
        said == f"notes in {config.tilde(config.config_path())} is 3, not a folder; "
        '"games/tcg" is used'
    )


def test_an_unknown_deck_is_named_in_one_line(mtg, opened):
    (mtg / "modern").mkdir(parents=True)

    assert "nosuch" in said_once("own", "nosuch", code=1)


def test_a_deck_note_that_is_not_utf8_is_named_in_one_line(mtg, opened):
    (mtg / "modern").mkdir(parents=True)
    (mtg / "modern" / "burn.md").write_bytes(b"---\ngame: mtg\n---\n\xff\xfe\n")

    assert "isn't UTF-8" in said_once("own", "burn", code=1)


def test_an_arena_export_that_is_missing_or_has_no_columns_is_refused(tmp_path):
    columns = tmp_path / "collection.csv"
    columns.write_text("set,rarity\nDMU,rare\n", encoding="utf-8")
    binary = tmp_path / "collection.txt"
    binary.write_bytes(b"\xff\xfe1 Forest\n")

    assert "does not exist" in refused("ingest", "arena", tmp_path / "none.txt")
    assert "collection.csv: expected columns like Name and Count" in refused(
        "ingest", "arena", columns
    )
    assert "isn't text in UTF-8" in refused("ingest", "arena", binary)


def test_writing_into_a_folder_that_is_not_there_is_named_in_one_line(tmp_path, opened):
    deck = tmp_path / "burn.txt"
    deck.write_text("4 Lightning Bolt\n", encoding="utf-8")
    missing = tmp_path / "missing" / "burn.txt"

    assert said_once("export", deck, "-o", missing, code=1).startswith(
        f"can't write {missing}"
    )


def test_a_stored_event_that_cannot_be_read_is_named_in_one_line():
    path = storage.stored_path("modern-league-2026-12-01")
    path.parent.mkdir(parents=True)
    path.write_text("{not json", encoding="utf-8")

    said = said_once("meta", "show", "modern-league-2026-12-01", "alice", code=1)

    assert said.startswith(f"{path} can't be read as a stored event") and said.endswith(
        "delete it"
    )


def test_a_sync_interval_below_one_minute_is_refused():
    assert "--interval" in refused("sync", "--interval", "0")


def test_a_source_definition_that_is_wrong_ends_the_command_in_one_line(
    monkeypatch, tmp_path
):
    monkeypatch.setattr(
        "riffle.curation.sources", lambda: {"broken": {"name": "broken"}}
    )

    said = said_once("captures", "reconcile", "--data-dir", tmp_path, code=1)

    assert "definition" in said


def test_a_value_from_a_list_is_checked_in_one_way_and_completed():
    taken = one_of(("modern", "legacy"), case_sensitive=False)

    assert taken["callback"]("Modern") == "modern"
    assert taken["callback"](["LEGACY"]) == ["legacy"]
    assert taken["callback"](None) is None
    assert taken["autocompletion"]("Le") == ["legacy"]
    assert taken["metavar"] == "<modern|legacy>"
    with pytest.raises(
        typer.BadParameter, match=r"'pauper' is not one of 'modern', 'legacy'\."
    ):
        taken["callback"]("pauper")
    assert "metavar" not in one_of(("a",), argument=True)


def test_the_earlier_exports_offer_the_forms_the_lists_write():
    from riffle import lists

    assert formats.FORMATS == lists.FORMS


@pytest.mark.parametrize(
    ("name", "command"),
    list(walk(get_command(app))),
    ids=lambda each: each if isinstance(each, str) else "",
)
def test_every_command_and_parameter_says_what_it_is_for(name, command):
    assert (command.help or "").strip(), f"{name} has no help"
    unexplained = [
        each.name for each in command.params if not getattr(each, "help", None)
    ]
    assert unexplained == [], f"{name}: {unexplained}"


@pytest.mark.parametrize(
    ("command", "shown"),
    [
        (["status"], "[default: 14; 1<=x<=90]"),
        (["init"], "[default: (asked for at a terminal when none is set)]"),
        (["prices", "log"], "[default: (every unticked #mtg/buy line's card)]"),
    ],
)
def test_help_prints_brackets_as_written(command, shown):
    assert shown in " ".join(riffle(*command, "--help").output.split())


@pytest.mark.parametrize(
    "reader", [each for each in cutover.READERS if each.name.startswith("riffle ")]
)
def test_each_earlier_reader_names_what_replaces_it_in_its_help(reader):
    help_text = " ".join(riffle(*reader.name.split()[1:], "--help").output.split())

    assert reader.command in help_text
