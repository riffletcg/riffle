import io
import re

import pytest

from riffle.common.tracker import Tracker, elapsed


class Terminal(io.StringIO):
    def isatty(self):
        return True


@pytest.mark.parametrize(
    ("seconds", "said"),
    [(0.42, "0.4s"), (12.4, "12s"), (185, "3m 05s"), (7620, "2h 07m")],
)
def test_a_duration_is_said_briefly(seconds, said):
    assert elapsed(seconds) == said


def test_off_a_terminal_each_ended_step_is_one_plain_line_with_the_utc_time(
    monkeypatch,
):
    monkeypatch.delenv("CI", raising=False)
    out, err = io.StringIO(), io.StringIO()
    tracker = Tracker(out, err)
    step = tracker.step("Scryfall bulk", total=7, unit="files")
    step.update(3)
    step.ok("7 files kept")
    tracker.step("tcgcsv").warn("no price file for 2 sets")
    tracker.step("mtgo.com").fail("no answer")
    tracker.step("nothing to say").drop()
    line = r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ok Scryfall bulk: 7 files kept \(0\.0s\)\n"
    assert re.fullmatch(line, out.getvalue())
    warned, failed = err.getvalue().splitlines()
    assert warned.endswith("warning tcgcsv: no price file for 2 sets (0.0s)")
    assert failed.endswith("failed mtgo.com: no answer (0.0s)")
    assert (tracker.warned, tracker.failed) == (["tcgcsv"], ["mtgo.com"])


def test_on_a_terminal_a_step_redraws_and_ends_in_colour(monkeypatch):
    monkeypatch.delenv("CI", raising=False)
    out = Terminal()
    tracker = Tracker(out, io.StringIO())
    step = tracker.step("Scryfall bulk", total=7, unit="files")
    step.update(3)
    step.ok()
    escape = chr(27)
    assert "Scryfall bulk  3 of 7 files" in out.getvalue()
    assert out.getvalue().endswith(f"{escape}[32m✔{escape}[0m Scryfall bulk (0.0s)\n")


def test_under_ci_a_terminal_gets_plain_lines(monkeypatch):
    monkeypatch.setenv("CI", "true")
    out = Terminal()
    step = Tracker(out, io.StringIO()).step("build")
    step.update(1, 2)
    step.ok()
    assert chr(27) not in out.getvalue()
    assert out.getvalue().endswith("ok build (0.0s)\n")


def test_a_step_ends_once():
    step = Tracker(quiet=True).step("build")
    step.ok()
    with pytest.raises(RuntimeError, match="ended twice"):
        step.fail("again")


def test_a_quiet_tracker_prints_nothing_and_still_remembers_failures(capsys):
    tracker = Tracker(quiet=True)
    tracker.step("build").fail("no captures")
    assert capsys.readouterr() == ("", "")
    assert tracker.failed == ["build"]
