"""The one run path: lock, time limit, log line, pings, and the jobs that follow."""

import io
import json
import os
import signal
import subprocess
import sys
import textwrap
import time

import pytest

from riffle.common import files, locks
from riffle.jobs import log, monitor, running
from riffle.jobs.settings import Settings
from tests.unit.jobs.support import MINUTE, NOW, Clock, table

CHECK = "https://monitor.example/ping/abc"


def ends(code, last="done"):
    """Return a stand-in for running the command, ending with a code and a last line."""
    return lambda command, timeout, out: (code, last)


def runs(tmp_path):
    return list(log.read(files.layout(tmp_path)))


def run(tmp_path, name="collect-one", **more):
    return running.run(
        name,
        table=table(tmp_path),
        root=tmp_path,
        clock=more.pop("clock", Clock()),
        **more,
    )


def test_a_run_that_ends_well_writes_one_line_and_exits_with_the_commands_code(
    tmp_path,
):
    seen = []

    def execute(command, timeout, out):
        seen.append((command, timeout))
        return 0, "8 attempts, 2 kept, 0 failed"

    assert run(tmp_path, execute=execute) == 0
    [line] = runs(tmp_path)
    assert (line.job, line.outcome, line.code) == ("collect-one", log.OK, 0)
    assert (line.started, line.finished) == (NOW, NOW + MINUTE)
    assert line.last == "8 attempts, 2 kept, 0 failed"
    assert seen[0][0][1:] == ["captures", "collect", "one"]
    assert seen[0][1] == 600
    assert log.going(files.layout(tmp_path), "collect-one") is None


def test_a_run_that_fails_exits_with_the_commands_code_and_says_so_in_the_log(tmp_path):
    assert run(tmp_path, execute=ends(3, "a check found something")) == 3
    [line] = runs(tmp_path)
    assert (line.outcome, line.code, line.failed) == (log.FAILED, 3, True)


def test_a_command_past_its_time_limit_is_recorded_as_a_timeout_and_exits_124(tmp_path):
    assert run(tmp_path, execute=ends(None, "still asking")) == running.TIMED_OUT
    [line] = runs(tmp_path)
    assert (line.outcome, line.code, line.last) == (log.TIMEOUT, 124, "still asking")


def test_a_run_that_finds_the_lock_held_records_locked_and_runs_nothing(tmp_path):
    ran = []
    with locks.lock(files.layout(tmp_path).jobs / "locks" / "collect-one"):
        assert run(tmp_path, execute=lambda *a: ran.append(a) or (0, "")) == 0
    [line] = runs(tmp_path)
    assert (line.outcome, line.failed, ran) == (log.LOCKED, False, [])


def test_a_run_that_ends_well_asks_for_each_following_job_and_a_failed_one_for_none(
    tmp_path,
):
    layout = files.layout(tmp_path)
    run(tmp_path, execute=ends(1))
    assert not running.requests(layout, "backup").exists()
    run(tmp_path, execute=ends(0))
    assert [path.name for path in running.requests(layout, "backup").iterdir()] == [
        "collect-one"
    ]


def test_a_job_takes_in_every_request_as_it_starts_so_later_ones_get_one_more_run(
    tmp_path,
):
    layout = files.layout(tmp_path)
    asked = running.requests(layout, "backup")

    def backing_up(command, timeout, out):
        assert list(asked.iterdir()) == []
        # Two collectors end while the backup is going.
        for collector in ("collect-one", "collect-two"):
            files.atomic_write(asked / collector, "now\n")
        return 0, ""

    files.atomic_write(asked / "collect-one", "earlier\n")
    run(tmp_path, "backup", execute=backing_up)
    assert sorted(path.name for path in asked.iterdir()) == [
        "collect-one",
        "collect-two",
    ]
    run(tmp_path, "backup", execute=ends(0))
    assert list(asked.iterdir()) == []


def test_each_run_pings_its_check_at_the_start_and_the_end_and_never_fails_for_a_ping(
    tmp_path,
):
    posted = []
    settings = Settings(monitor={"collect-one": CHECK})

    def send(address, body):
        posted.append((address, body.decode()))
        raise OSError(f"{address} did not answer")

    assert run(tmp_path, execute=ends(0, "all kept"), settings=settings, send=send) == 0
    assert (
        run(tmp_path, execute=ends(1, "one failed"), settings=settings, send=send) == 1
    )
    assert [address for address, _text in posted] == [
        f"{CHECK}/start",
        CHECK,
        f"{CHECK}/start",
        f"{CHECK}/fail",
    ]
    assert posted[1][1] == "all kept"
    assert "one failed" in posted[3][1] and "a feed is late or failing" in posted[3][1]


def test_a_job_with_no_check_pings_nothing(tmp_path):
    posted = []
    run(tmp_path, execute=ends(0), send=lambda *said: posted.append(said))
    assert posted == []


def test_a_run_killed_outright_leaves_a_mark_and_the_next_run_writes_its_line(tmp_path):
    layout = files.layout(tmp_path)
    log.started(layout, "collect-one", NOW - 10 * MINUTE)
    killed = monitor.last_run(layout, "collect-one")
    assert (killed.outcome, killed.started, killed.finished) == (
        log.KILLED,
        NOW - 10 * MINUTE,
        None,
    )
    run(tmp_path, execute=ends(0))
    first, second = runs(tmp_path)
    assert (first.outcome, first.started, first.finished, first.failed) == (
        log.KILLED,
        NOW - 10 * MINUTE,
        None,
        True,
    )
    assert second.outcome == log.OK


def test_the_real_command_is_run_with_its_output_passed_on_and_its_last_line_kept(
    tmp_path,
):
    out = io.StringIO()
    code, last = running.execute(
        [sys.executable, "-c", "print('one'); print('two'); print()"], 30, out
    )
    assert (code, last, out.getvalue()) == (0, "two", "one\ntwo\n\n")


def test_a_real_command_past_its_limit_is_stopped_with_everything_it_started(tmp_path):
    started = time.monotonic()
    script = (
        "import subprocess, sys; print('began', flush=True); "
        "subprocess.run(['sleep', '60'])"
    )
    code, last = running.execute([sys.executable, "-c", script], 1, io.StringIO())
    assert (code, last) == (None, "began")
    assert time.monotonic() - started < 20


def test_a_command_that_cannot_be_started_fails_with_the_reason(tmp_path):
    code, last = running.execute([str(tmp_path / "no-such-program")], 5, io.StringIO())
    assert code == running.MISSING and "could not be started" in last


def test_the_word_riffle_is_this_installations_own_program_and_other_words_are_left(
    tmp_path,
):
    assert running.words(["riffle", "jobs", "status"])[1:] == ["jobs", "status"]
    assert running.words(["riffle", "jobs", "status"])[0].endswith("riffle")
    assert running.words(["true"]) == ["true"]


SCRIPT = """
import sys
from pathlib import Path
from riffle.jobs import running, table
sys.exit(
    running.run("slow", table=table.read(Path(sys.argv[1])), root=Path(sys.argv[2]))
)
"""

SLOW = """
version = 1
[[jobs]]
name = "slow"
command = ["sh", "-c", "echo began; sleep 60"]
every_seconds = 300
timeout_seconds = 600
"""


@pytest.mark.parametrize(
    ("sign", "outcome", "left"),
    [(signal.SIGTERM, log.KILLED, False), (signal.SIGKILL, None, True)],
)
def test_a_run_told_to_stop_writes_its_line_and_one_killed_outright_leaves_its_mark(
    tmp_path, sign, outcome, left
):
    path = tmp_path / "jobs.toml"
    path.write_text(SLOW, encoding="utf-8")
    data = tmp_path / "data"
    layout = files.layout(data)
    process = subprocess.Popen(
        [sys.executable, "-c", textwrap.dedent(SCRIPT), str(path), str(data)],
        stdout=subprocess.PIPE,
    )
    assert process.stdout.readline() == b"began\n"
    os.kill(process.pid, sign)
    process.wait(30)
    recorded = [
        json.loads(line)["outcome"]
        for line in (layout.jobs / "log").rglob("*.jsonl")
        for line in line.read_text().splitlines()
    ]
    assert recorded == ([outcome] if outcome else [])
    assert (log.going(layout, "slow") is not None) is left
    assert process.returncode == (-signal.SIGKILL if left else running.STOPPED)
