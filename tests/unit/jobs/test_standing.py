"""The status: what is late, what failed, and what is paused, read from files alone."""

import os
import subprocess
import sys
from datetime import timedelta
from types import SimpleNamespace

import riffle
from riffle.common import files, times
from riffle.jobs import backup, log, running, standing
from riffle.jobs.log import Run
from riffle.jobs.settings import Copy, Settings
from tests.unit.captures.support import TARGETS
from tests.unit.jobs.support import MINUTE, NOW, daily, table

DAY = timedelta(days=1)
HOUR = timedelta(hours=1)
KINGDOM = TARGETS["cardkingdom"]


def ran(tmp_path, job, started, outcome=log.OK, code=0, last=""):
    log.record(Run(job, started, started + MINUTE, outcome, code, last), root=tmp_path)


def stands(tmp_path, now=NOW, settings=None):
    tmp_path.mkdir(exist_ok=True)
    return standing.status(
        table(tmp_path), settings or Settings(), root=tmp_path, now=now
    )


def timers(said):
    return {timer.job: timer.state for timer in said.jobs}


def test_an_empty_data_directory_reads_as_jobs_that_never_ran_and_nothing_else(
    tmp_path,
):
    said = standing.status(table(tmp_path), Settings(), root=tmp_path / "none", now=NOW)
    assert timers(said) == {
        "collect-one": standing.NEVER,
        "backup": standing.FINE,
        "nightly": standing.NEVER,
    }
    assert (said.feeds, said.waits, said.copies, said.second, said.build) == (
        [],
        [],
        [],
        None,
        None,
    )
    assert said.problems == [
        "the job collect-one: never ran",
        "the job nightly: never ran",
    ]


def test_a_job_is_fine_while_its_last_run_ended_well_within_its_interval_and_its_limit(
    tmp_path,
):
    ran(tmp_path, "collect-one", NOW - 14 * MINUTE)
    ran(tmp_path, "nightly", NOW - 20 * HOUR)
    said = stands(tmp_path)
    assert timers(said) == {
        "collect-one": standing.FINE,
        "backup": standing.FINE,
        "nightly": standing.FINE,
    }
    assert said.problems == []


def test_a_job_is_late_once_its_interval_and_time_limit_have_passed_since_it_started(
    tmp_path,
):
    ran(tmp_path, "collect-one", NOW - 16 * MINUTE)
    ran(tmp_path, "nightly", NOW - 25 * HOUR)
    said = stands(tmp_path)
    assert timers(said)["collect-one"] == standing.LATE
    assert timers(said)["nightly"] == standing.LATE
    assert said.problems[0] == "the job collect-one: last started 2026-12-02T11:44:00Z"


def test_a_job_that_follows_others_is_late_when_a_request_has_waited_past_its_limit(
    tmp_path,
):
    asked = running.requests(files.layout(tmp_path), "backup") / "collect-one"
    files.atomic_write(asked, "now\n")
    assert timers(stands(tmp_path, now=times.now()))["backup"] == standing.FINE
    old = times.now().timestamp() - 2 * 3600
    os.utime(asked, (old, old))
    said = stands(tmp_path, now=times.now())
    assert timers(said)["backup"] == standing.LATE
    assert (
        "the job backup: a run asked for has waited longer than its time limit"
        in said.problems
    )


def test_a_failed_run_is_named_with_how_it_ended_and_a_locked_one_says_nothing(
    tmp_path,
):
    ran(tmp_path, "collect-one", NOW - 6 * MINUTE, log.TIMEOUT, 124, "still asking")
    ran(tmp_path, "collect-one", NOW - 5 * MINUTE, log.LOCKED, None)
    ran(tmp_path, "backup", NOW - 5 * MINUTE, log.FAILED, 1, "no space left")
    said = stands(tmp_path)
    assert timers(said)["collect-one"] == standing.FAILED
    assert "the job collect-one: passed its time limit: still asking" in said.problems
    assert "the job backup: ended failed: no space left" in said.problems


def test_a_job_killed_mid_run_leaves_a_mark_the_status_can_explain(tmp_path):
    data = tmp_path / "data"
    path = tmp_path / "jobs.toml"
    path.write_text(
        'version = 1\n[[jobs]]\nname = "collect-one"\ncommand = ["sh", "-c", '
        '"echo began; sleep 60"]\n'
        "every_seconds = 300\ntimeout_seconds = 600\n"
    )
    script = (
        "import sys; from pathlib import Path; from riffle.jobs import running, "
        "table;running.run('collect-one', table=table.read(Path(sys.argv[1])), "
        "root=Path(sys.argv[2]))"
    )
    process = subprocess.Popen(
        [sys.executable, "-c", script, str(path), str(data)], stdout=subprocess.PIPE
    )
    assert process.stdout.readline() == b"began\n"
    going = standing.status(table(tmp_path), Settings(), root=data, now=times.now())
    assert timers(going)["collect-one"] == standing.RUNNING
    assert not [problem for problem in going.problems if "collect-one" in problem]
    process.kill()
    process.wait(30)

    said = standing.status(table(tmp_path), Settings(), root=data, now=times.now())
    [timer] = [timer for timer in said.jobs if timer.job == "collect-one"]
    assert (timer.state, timer.last.outcome, timer.last.finished) == (
        standing.KILLED,
        log.KILLED,
        None,
    )
    assert timer.why.startswith("killed mid-run: started ") and timer.why.endswith(
        "and left no line"
    )
    assert f"the job collect-one: {timer.why}" in said.problems
    assert list(log.read(files.layout(data))) == []


def test_a_feed_is_late_by_its_own_record_and_not_before_it_has_taught_one(tmp_path):
    daily(tmp_path, days=10, until=NOW - HOUR)
    assert stands(tmp_path, now=NOW + 3 * DAY).feeds == []
    daily(tmp_path / "taught", until=NOW - HOUR)
    [feed] = stands(tmp_path / "taught").feeds
    assert (feed.source, feed.feed, feed.late, feed.usual, feed.last) == (
        "cardkingdom",
        "pricelist",
        False,
        DAY,
        NOW - HOUR,
    )
    late = stands(tmp_path / "taught", now=NOW + 2 * DAY)
    assert late.feeds[0].late
    assert (
        "cardkingdom pricelist is late: its last publish was made 2026-12-02T11:00:00Z"
        in late.problems
    )


def test_a_feed_whose_last_three_attempts_failed_is_failing(tmp_path):
    from dataclasses import replace

    from riffle.captures.writing import COLLECTOR, Writer
    from riffle.sources.contract import Outcome
    from tests.providers.support import defined
    from tests.unit.captures.support import fetched

    silent = replace(
        fetched(KINGDOM.url, b"", NOW),
        status_line=None,
        body=None,
        outcome=Outcome.TRANSPORT,
        detail="timed out",
    )
    with Writer(
        files.layout(tmp_path), "cardkingdom", defined("cardkingdom").store, COLLECTOR
    ) as writer:
        for back in (3, 2):
            writer.exchange(
                "pricelist", silent, NOW - back * MINUTE, NOW - back * MINUTE
            )
        assert stands(tmp_path).feeds == []
        writer.exchange("pricelist", silent, NOW - MINUTE, NOW - MINUTE)
    said = stands(tmp_path)
    assert [(feed.feed, feed.failing, feed.outcome) for feed in said.feeds] == [
        ("pricelist", True, "transport")
    ]
    assert (
        "cardkingdom pricelist is failing: its last attempt was transport"
        in said.problems
    )


def test_waits_a_source_asked_for_are_named_and_one_longer_than_a_day_is_a_problem(
    tmp_path,
):
    state = files.layout(tmp_path).state("cardkingdom")
    waits = {"pricelist": times.stamp(NOW + HOUR), "sealed": times.stamp(NOW - HOUR)}
    files.write_json(state / "not_before.json", {"version": 1, "data": waits})
    files.write_json(
        state / "pace.json",
        {"version": 1, "data": {"paused_until": times.stamp(NOW + 2 * DAY)}},
    )
    said = stands(tmp_path)
    assert [(wait.feed, wait.until, wait.long) for wait in said.waits] == [
        ("", NOW + 2 * DAY, True),
        ("pricelist", NOW + HOUR, False),
    ]
    assert (
        "cardkingdom waits until 2026-12-04T12:00:00Z, more than a day away"
        in said.problems
    )
    assert (
        "  paused: cardkingdom pricelist until 2026-12-02T13:00:00Z"
        in standing.lines(said)
    )


def test_captures_are_counted_by_day_and_a_copy_that_lacks_old_ones_is_a_problem(
    tmp_path,
):
    daily(tmp_path, days=3, until=NOW - HOUR)
    held = Settings(copies=(Copy("first", tmp_path / "r", tmp_path / "p"),))
    said = stands(tmp_path, settings=held)
    assert (
        said.captures["today"],
        said.captures["yesterday"],
        said.captures["all"],
    ) == (1, 1, 3)
    assert said.captures["bytes"] > 0 and said.disk["free"] > 0
    [copy] = said.copies
    assert (copy.waiting, copy.oldest, copy.at) == (3, NOW - HOUR - 2 * DAY, None)
    assert (
        "the copy first lacks 3 captures, the oldest from 2026-11-30T11:00:00Z"
        in said.problems
    )
    record = {
        "version": 1,
        "at": times.stamp(NOW),
        "snapshot": "abc",
        "journals": backup.journals(tmp_path),
    }
    files.write_json(tmp_path / "jobs" / "backup" / "first.json", record)
    assert not [
        problem
        for problem in stands(tmp_path, settings=held).problems
        if "copy" in problem
    ]


def test_the_status_reads_as_lines_for_a_person_with_each_problem_last(tmp_path):
    ran(tmp_path, "collect-one", NOW - 3 * MINUTE)
    ran(tmp_path, "nightly", NOW - 3 * HOUR, log.FAILED, 1, "it broke")
    said = stands(tmp_path)
    assert standing.lines(said) == [
        "feeds: 0 judged, 0 late, 0 failing, 0 paused",
        "captures: 0 today, 0 yesterday, 0 in 30 days, 0 bytes of records",
        "jobs:",
        "  collect-one: ok (ok 3 min ago)",
        "  backup: ok",
        "  nightly: failed (failed 3 h ago)",
        "copies: none are named in the settings",
        f"disk: {said.disk['free']:,} bytes free of {said.disk['total']:,}",
        "problem: the job nightly: ended failed: it broke",
    ]


def test_the_status_names_the_newest_kept_build_through_the_builds_own_interface(
    tmp_path, monkeypatch
):
    held = {
        "build_id": "20261202-b",
        "created": "2026-12-02T03:00:00Z",
        "code": {"version": "0"},
    }
    kept = SimpleNamespace(
        builds=lambda root: ["20261201-a", "20261202-b"],
        manifest=lambda build_id, root: {"20261202-b": held}[build_id],
    )
    monkeypatch.setitem(sys.modules, "riffle.build", kept)
    monkeypatch.setattr(riffle, "build", kept, raising=False)
    assert stands(tmp_path).build is None
    (tmp_path / "builds").mkdir()
    said = stands(tmp_path)
    assert said.build == {
        "build": "20261202-b",
        "made": "2026-12-02T03:00:00Z",
        "code": {"version": "0"},
    }
    assert "build: 20261202-b, made 2026-12-02T03:00:00Z" in standing.lines(said)


def test_the_status_imports_no_scheduler_and_none_of_the_build(tmp_path):
    script = (
        "import sys; from riffle.jobs import standing;heavy = ('duckdb', 'pyarrow', "
        "'dbt', 'typer'); ours = ('riffle.ops', 'riffle.build', "
        "'riffle.cli');print(sorted(m for m in sys.modules if m.split('.')[0] in heavy "
        "or m.startswith(ours)))"
    )
    assert (
        subprocess.run(
            [sys.executable, "-c", script], capture_output=True, text=True, check=True
        ).stdout
        == "[]\n"
    )
