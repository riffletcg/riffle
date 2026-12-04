"""The orchestrator's definitions: they load, each asset runs its task, and the lists agree."""

import os
import subprocess
import sys
from dataclasses import replace

import dagster as dg
import pytest

from riffle.common import files
from riffle.jobs import log
from riffle.pipeline import definitions, tasks
from riffle.pipeline.definitions import Place


def lines(root):
    return [(run.job, run.outcome, run.last) for run in log.read(files.layout(root))]


@pytest.fixture
def asked(monkeypatch):
    """Put a stand-in in place of every task's function, which notes what it was given."""
    calls = []

    def standing_in(name):
        def function(*args, root=None):
            calls.append((name, args, root))
            return f"{name} done"

        return function

    for name, task in tasks.TASKS.items():
        monkeypatch.setitem(tasks.TASKS, name, replace(task, function=standing_in(name)))
    return calls


def test_the_definitions_load_with_their_jobs_schedules_and_sensor():
    defs = definitions.defs

    assert {job.name for job in defs.resolve_all_job_defs()} >= {"parse", "daily", "verify"}
    assert defs.resolve_schedule_def("daily_schedule").cron_schedule == "0 4 * * *"
    assert defs.resolve_schedule_def("verify_schedule").cron_schedule == "0 6 * * 0"
    assert defs.resolve_sensor_def("new_captures").job_name == "parse"


@pytest.mark.parametrize("name", sorted(tasks.TASKS))
def test_each_asset_runs_its_task_once_and_records_the_run(name, tmp_path, asked):
    place = Place(data_dir=str(tmp_path), mac="mac:builds")

    done = dg.materialize([definitions.JOB_OF[name]], resources={"place": place})

    assert done.success
    args = ("mac:builds",) if name == "sync" else ()
    assert asked == [(name, args, tmp_path)]
    assert lines(tmp_path) == [(name, log.OK, f"{name} done")]


def test_an_asset_whose_task_fails_fails_its_run_and_is_recorded_as_failed(tmp_path, monkeypatch):
    def broken(*, root=None):
        raise tasks.Failed("build b2 made again differs in catalog.items")

    monkeypatch.setitem(tasks.TASKS, "verify-build", replace(tasks.TASKS["verify-build"], function=broken))

    done = dg.materialize(
        [definitions.verification], resources={"place": Place(data_dir=str(tmp_path))}, raise_on_error=False
    )

    assert not done.success
    assert lines(tmp_path) == [("verify-build", log.FAILED, "build b2 made again differs in catalog.items")]


def test_the_daily_job_runs_after_the_parse_in_the_order_of_the_data(tmp_path, asked):
    job = definitions.defs.resolve_job_def("daily")

    job.execute_in_process(resources={"place": Place(data_dir=str(tmp_path))})

    order = [name for name, _args, _root in asked]
    assert order[:2] == ["parse", "build"]
    assert order.index("pictures") < order.index("recognition-index")
    assert set(order) == set(tasks.TASKS) - {"verify-build"}


def test_every_task_has_an_asset_and_every_asset_is_in_a_scheduled_job():
    defs = definitions.defs
    scheduled = {
        key
        for job in ("parse", "daily", "verify")
        for key in defs.resolve_job_def(job).asset_layer.selected_asset_keys
    }

    assert set(definitions.JOB_OF) == set(tasks.TASKS)
    assert {asset.key for asset in definitions.ASSETS} == {asset.key for asset in definitions.JOB_OF.values()}
    assert scheduled == {asset.key for asset in definitions.ASSETS}


def test_the_sensor_asks_for_a_parse_when_a_journal_is_written_and_not_again(tmp_path):
    journal = tmp_path / "captures" / "index" / "scryfall" / "2026" / "12.journal"
    journal.parent.mkdir(parents=True)
    journal.write_text("a line\n", encoding="utf-8")
    place = Place(data_dir=str(tmp_path))

    first = definitions.new_captures(dg.build_sensor_context(resources={"place": place}), place=place)
    again = definitions.new_captures(
        dg.build_sensor_context(cursor=first.cursor, resources={"place": place}), place=place
    )

    assert len(first.run_requests) == 1
    assert isinstance(again, dg.SkipReason)


def test_the_sensor_finds_nothing_in_an_empty_data_directory(tmp_path):
    assert definitions.newest_journal(tmp_path) == 0


def test_the_jobs_status_works_where_the_orchestrator_cannot_be_imported(tmp_path):
    code = (
        "import sys; sys.modules['dagster'] = None\n"
        "from riffle.jobs import Settings, status, table\n"
        "said = status(table.read(), Settings())\n"
        "assert 'dagster' not in [name.split('.')[0] for name in sys.modules if sys.modules[name]]\n"
        "print(len(said.jobs))\n"
    )
    done = subprocess.run(
        [sys.executable, "-c", code],
        capture_output=True,
        text=True,
        check=False,
        env={**os.environ, files.DATA_ENV: str(tmp_path)},
    )

    assert done.returncode == 0, done.stderr
    assert int(done.stdout) > 0
