"""riffle analysis and riffle lists: running an analysis, and reading lists, under the contract."""

import json

from typer.testing import CliRunner

from riffle.analysis import running
from riffle.cli import app
from tests.build.support import owned


def run(*args: object):
    return CliRunner().invoke(app, [str(each) for each in args])


def test_the_list_of_analyses_names_every_one_and_its_parameters():
    result = run("analysis", "list", "--json")

    assert result.exit_code == 0, result.output
    said = {each["name"]: each for each in json.loads(result.output)}
    assert set(said) == set(running.ANALYSES)
    assert {
        "name": "format",
        "kind": "str",
        "default": "",
        "help": said["legality"]["parameters"][0]["help"],
    } in (said["legality"]["parameters"])


def test_a_run_writes_its_folder_and_a_verify_of_it_finds_nothing_wrong(tmp_path):
    root, _made = owned()
    out = tmp_path / "out"

    result = run(
        "analysis", "run", "legality", "--set", "format=modern", "--out", out, "--data-dir", root, "--json"
    )

    assert result.exit_code == 0, result.output
    said = json.loads(result.output)
    assert said["folder"] == str(out) and (out / "README.md").is_file()
    checked = run("analysis", "verify", out, said["run_id"])
    assert checked.exit_code == 0, checked.output
    assert checked.output.splitlines()[-1] == f"{out}: holds run {said['run_id']}"


def test_a_changed_output_is_found_by_verify_with_exit_3(tmp_path):
    root, _made = owned()
    out = tmp_path / "out"
    said = json.loads(run("analysis", "run", "colours", "--out", out, "--data-dir", root, "--json").output)
    (out / "README.md").write_text("changed\n", encoding="utf-8")

    result = run("analysis", "verify", out, said["run_id"])

    assert result.exit_code == 3


def test_an_unknown_analysis_or_parameter_is_asked_wrongly_and_exits_2(tmp_path):
    root, _made = owned()

    unknown = run("analysis", "run", "nothing", "--data-dir", root)
    wrong = run(
        "analysis", "run", "legality", "--set", "colour=red", "--data-dir", root, "--out", tmp_path / "a"
    )
    unwritten = run("analysis", "run", "legality", "--set", "format", "--data-dir", root)

    assert (unknown.exit_code, wrong.exit_code, unwritten.exit_code) == (2, 2, 2)
    assert "there is no analysis 'nothing'" in unknown.output


def test_the_lists_are_shown_with_their_cards_and_one_list_with_its_lines():
    root, _made = owned()

    every = run("lists", "show", "--data-dir", root)
    one = run("lists", "show", "--list", "decks/burn", "--data-dir", root, "--json")

    assert every.exit_code == 0, every.output
    assert every.output.startswith("decks/burn: mtg, ")
    lines = json.loads(one.output)[0]["lines"]
    assert {"section": "main", "count": 4, "name": "Lightning Bolt"}.items() <= lines[0].items()


def test_a_list_not_kept_fails_with_exit_1_naming_it():
    root, _made = owned()

    result = run("lists", "show", "--list", "decks/none", "--data-dir", root)

    assert result.exit_code == 1
    assert "no list named decks/none among the owned lists" in result.output


def test_a_list_is_written_in_another_app_s_form_and_an_unknown_form_exits_2():
    root, _made = owned()

    written = run("lists", "write", "moxfield", "--data-dir", root)
    unknown = run("lists", "write", "nowhere", "--data-dir", root)

    assert written.exit_code == 0, written.output
    assert "4 Lightning Bolt" in written.output
    assert unknown.exit_code == 2
