"""The table of jobs: what a row may say, and what is refused."""

from datetime import timedelta

import pytest

from riffle import curation
from riffle.common.errors import Unreadable
from riffle.jobs import table as tables
from tests.unit.jobs.support import TABLE, table


def test_a_row_is_read_with_its_timers_its_limit_and_its_defaults(tmp_path):
    read = table(tmp_path)
    collect, backup, nightly = (
        read.job(name) for name in ("collect-one", "backup", "nightly")
    )
    assert collect.command == ("riffle", "captures", "collect", "one")
    assert (collect.every, collect.timeout) == (
        timedelta(minutes=5),
        timedelta(minutes=10),
    )
    assert (collect.retries, collect.retry) == (0, timedelta(minutes=1))
    assert (backup.retries, backup.retry, backup.after) == (
        2,
        timedelta(minutes=5),
        ("collect-*",),
    )
    assert [str(at) for at in nightly.at] == ["02:00", "Sun 04:30"]


def test_a_job_follows_the_jobs_its_pattern_names_and_never_itself(tmp_path):
    read = table(tmp_path)
    assert [job.name for job in read.followers("collect-one")] == ["backup"]
    assert read.followers("backup") == []
    assert read.followers("nightly") == []


def test_a_jobs_period_is_the_longest_its_own_timers_leave_between_runs(tmp_path):
    read = table(tmp_path)
    assert read.job("collect-one").period == timedelta(minutes=5)
    assert read.job("nightly").period == timedelta(days=1)
    assert read.job("backup").period is None


@pytest.mark.parametrize(
    ("change", "why"),
    [
        (("version = 1", "version = 2"), "version 2"),
        (('name = "nightly"', 'name = "Nightly Job"'), "not a job's name"),
        (('at = ["02:00", "Sun 04:30"]', 'at = ["25:00"]'), "not a time"),
        (('at = ["02:00", "Sun 04:30"]', ""), "no timer"),
        (('after = ["collect-*"]', 'after = ["nothing-*"]'), "names no other job"),
        (("retries = 2", "retires = 2"), "does not know"),
        (('name = "nightly"', 'name = "backup"'), "listed twice"),
        (("timeout_seconds = 60\n", ""), "no timeout_seconds"),
        (("timeout_seconds = 60\n", "timeout_seconds = 0\n"), "not above zero"),
    ],
)
def test_a_row_that_is_not_a_job_is_refused_with_the_reason(tmp_path, change, why):
    with pytest.raises(Unreadable, match=why):
        table(tmp_path, TABLE.replace(*change))


def test_a_table_that_is_not_there_is_an_error(tmp_path):
    with pytest.raises(Unreadable, match=r"none\.toml: is missing"):
        tables.read(tmp_path / "none.toml")


def test_the_shipped_table_collects_each_source_not_held_with_a_heartbeat_and_backup():
    shipped = tables.read()
    collectors = [name for name in shipped.jobs if name.startswith("collect-")]
    asked = sorted(
        source for source, table in curation.sources().items() if not table.get("held")
    )
    assert collectors == [f"collect-{source}" for source in asked]
    for name in collectors:
        assert shipped.job(name).command[3] == name.removeprefix("collect-")
        assert {job.name for job in shipped.followers(name)} == {"heartbeat", "backup"}
        assert shipped.job(name).command[:3] == ("riffle", "captures", "collect")
    assert {job.name for job in shipped.followers("reconcile")} == {"backup"}
