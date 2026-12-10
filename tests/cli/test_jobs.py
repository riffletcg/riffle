"""riffle jobs, and the two captures commands the timer jobs added.

Each runs over temporary folders.
"""

import json
import shutil
from datetime import timedelta
from pathlib import Path

import pytest

from riffle import config
from riffle.common import files, times
from riffle.jobs import backup, log, monitor, tools
from riffle.jobs.tools import Done
from tests.cli.conftest import document, lines
from tests.conftest import invoke
from tests.unit.captures import test_reconcile
from tests.unit.captures.support import FIXTURE, TARGETS, keep
from tests.unit.jobs.support import Tools

TABLE = """
version = 1

[[jobs]]
name = "say"
command = ["sh", "-c", "echo said; exit 0"]
every_seconds = 300
timeout_seconds = 60
runbook = "what to read"

[[jobs]]
name = "break"
command = ["sh", "-c", "echo broke; exit 7"]
at = ["02:00"]
timeout_seconds = 60

[[jobs]]
name = "follow"
command = ["true"]
after = ["say"]
timeout_seconds = 60
"""
SETTINGS = """
[jobs]
notify_url = "https://push.example/a-topic"

[jobs.monitor]
say = "https://monitor.example/ping/say"

[jobs.backup.copies.first]
repository_file = "~/first-repository"
password_file = "~/first-password"
"""
SUMMARY = json.dumps({"message_type": "summary", "snapshot_id": "abc123"})


@pytest.fixture
def table(tmp_path) -> str:
    path = tmp_path / "jobs.toml"
    path.write_text(TABLE, encoding="utf-8")
    return str(path)


@pytest.fixture
def settings() -> None:
    """Give the configuration a ``[jobs]`` table."""
    with config.config_path().open("a", encoding="utf-8") as f:
        f.write(SETTINGS)


@pytest.fixture
def posted(monkeypatch) -> list[tuple[str, str]]:
    """Keep what would be posted to a monitor or as a notice, and post nothing."""
    seen: list[tuple[str, str]] = []
    monkeypatch.setattr(
        monitor, "post", lambda address, body: seen.append((address, body.decode()))
    )
    return seen


@pytest.fixture
def ran(monkeypatch) -> Tools:
    """Stand in for restic, rclone, zfs, and the scheduler; keep calls, make none."""
    fake = Tools(
        (["restic", "backup"], Done(0, out=SUMMARY)),
        (
            ["restic", "snapshots"],
            Done(
                0,
                out='[{"id": "abc123", "time": "2026-12-01T03:40:00Z", "tags": '
                '["nightly"]}]',
            ),
        ),
        (
            ["restic", "restore"],
            lambda command, cwd: (
                shutil.copytree(FIXTURE, command[command.index("--target") + 1])
                and Done(0)
            ),
        ),
    )
    monkeypatch.setattr(tools, "run", fake)
    return fake


def test_list_says_when_each_job_runs_its_limit_and_its_command(table):
    assert lines("jobs", "list", "--table", table) == [
        "say: every 300 s; at most 60 s; sh -c echo said; exit 0",
        "break: at 02:00 UTC; at most 60 s; sh -c echo broke; exit 7",
        "follow: after say; at most 60 s; true",
    ]
    listed = document("jobs", "list", "--table", table)
    assert [
        (job["name"], job["every_seconds"], job["at"], job["after"]) for job in listed
    ] == [
        ("say", 300.0, [], []),
        ("break", None, ["02:00"], []),
        ("follow", None, [], ["say"]),
    ]
    shipped = document("jobs", "list")
    assert len(shipped) >= 16
    # Every shipped job runs as an account of its own kind, and names the secrets it is
    # handed.
    assert all(job["account"] and job["credentials"] for job in shipped)


def test_run_runs_the_job_writes_its_line_asks_for_followers_and_exits_with_its_code(
    table, tmp_path, settings, posted
):
    where = ("--table", table, "--data-dir", str(tmp_path / "data"))
    assert invoke("jobs", "run", "say", *where).exit_code == 0
    assert invoke("jobs", "run", "break", *where).exit_code == 7
    layout = files.layout(tmp_path / "data")
    assert [(run.job, run.outcome, run.code, run.last) for run in log.read(layout)] == [
        ("say", "ok", 0, "said"),
        ("break", "failed", 7, "broke"),
    ]
    assert [path.name for path in (layout.jobs / "requests" / "follow").iterdir()] == [
        "say"
    ]
    assert posted[:2] == [
        ("https://monitor.example/ping/say/start", ""),
        ("https://monitor.example/ping/say", "said"),
    ]
    assert len(posted) == 2


def test_run_refuses_a_job_the_table_does_not_have_as_a_usage_error(table, tmp_path):
    result = invoke(
        "jobs", "run", "nothing", "--table", table, "--data-dir", str(tmp_path)
    )
    assert result.exit_code == 2
    assert "nothing is not a job; there are say, break, follow" in result.output


def test_run_with_notify_tells_of_the_failure_itself_and_notify_tells_once(
    table, tmp_path, settings, posted
):
    where = ("--table", table, "--data-dir", str(tmp_path / "data"))
    assert invoke("jobs", "run", "break", "--notify", *where).exit_code == 7
    [(address, text)] = posted
    assert address == "https://push.example/a-topic"
    assert text.startswith(
        "break failed with exit code 7; it started "
    ) and text.endswith("Its last line: broke")
    assert lines("jobs", "notify", "break", *where) == ["break: nothing to tell"]
    assert lines("jobs", "notify", "say", *where) == ["say: nothing to tell"]
    assert len(posted) == 1


def test_notify_tells_of_a_failed_run_the_scheduler_reports(
    table, tmp_path, settings, posted
):
    where = ("--table", table, "--data-dir", str(tmp_path / "data"))
    invoke("jobs", "run", "break", *where)
    [said] = lines("jobs", "notify", "break", *where)
    assert said.startswith("break failed with exit code 7")
    assert [address for address, _text in posted] == ["https://push.example/a-topic"]


def test_install_check_shows_drift_and_exits_3_and_install_writes_the_units(
    table, tmp_path, ran
):
    folder = tmp_path / "units"
    where = (
        "--table",
        table,
        "--units",
        str(folder),
        "--data-dir",
        str(tmp_path / "data"),
    )
    drift = document("jobs", "install", "--check", *where, code=3)
    assert {change["what"] for change in drift["changes"]} == {"missing"}
    assert not folder.exists() and ran.calls == []
    wrote = lines("jobs", "install", *where)
    assert wrote[-1].endswith(f"units in {folder}: {len(wrote) - 1} changed")
    assert len(list(folder.iterdir())) == len(wrote) - 1
    assert ran.calls
    assert lines("jobs", "install", "--check", *where)[-1].endswith("0 differ")
    next(folder.iterdir()).write_text("changed by hand\n", encoding="utf-8")
    assert lines("jobs", "install", "--check", *where, code=3)[0].endswith(
        ": different"
    )


def test_status_names_what_is_late_and_what_failed_and_exits_3_until_nothing_is(
    table, tmp_path
):
    where = ("--table", table, "--data-dir", str(tmp_path / "data"))
    fresh = lines("jobs", "status", *where, code=3)
    assert "problem: the job say: never ran" in fresh
    invoke("jobs", "run", "say", *where)
    invoke("jobs", "run", "break", *where)
    said = document("jobs", "status", *where, code=3)
    assert said["problems"] == ["the job break: ended failed: broke"]
    assert [(job["job"], job["state"]) for job in said["jobs"]] == [
        ("say", "ok"),
        ("break", "failed"),
        ("follow", "ok"),
    ]
    only = tmp_path / "only.toml"
    only.write_text(TABLE.split('[[jobs]]\nname = "break"')[0], encoding="utf-8")
    assert lines(
        "jobs", "status", "--table", str(only), "--data-dir", str(tmp_path / "data")
    )[3] == ("  say: ok (ok 0 min ago)")


def test_heartbeat_writes_the_file_and_exits_3_while_the_collectors_are_not_asking(
    tmp_path,
):
    where = ("--data-dir", str(tmp_path))
    quiet = lines("jobs", "heartbeat", *where, code=3)
    assert quiet == [
        f"heartbeat: 0 feeds, written to {tmp_path / 'jobs' / 'heartbeat.json'}",
        "the collectors are not asking: newest attempt none on record, 2100 s allowed",
    ]
    keep(tmp_path, TARGETS["cardkingdom"], times.now() - timedelta(minutes=1))
    done = document("jobs", "heartbeat", *where)
    assert (done["alive"], done["uploaded"], done["feeds"]) == (True, False, 0)
    held = json.loads((tmp_path / "jobs" / "heartbeat.json").read_text())
    assert (held["version"], held["feeds"]) == (1, [])


def test_snapshot_takes_the_days_snapshot_of_the_dataset_the_settings_name(
    settings, ran
):
    with config.config_path().open("a", encoding="utf-8") as f:
        f.write('\n[jobs.backup]\ndataset = "tank/data"\n')
    [said] = lines("jobs", "snapshot")
    assert said.startswith("tank/data@riffle-daily-") and said.endswith(
        "taken; 0 older than a month destroyed"
    )
    assert ran.ran("zfs", "list")[0][-1] == "tank/data"


def test_snapshot_without_a_dataset_fails_with_the_setting_to_give():
    result = invoke("jobs", "snapshot")
    assert result.exit_code == 1
    assert "set dataset under [jobs.backup]" in result.output


def test_backup_copies_to_every_copy_skips_if_nothing_is_new_and_reads_back_if_asked(
    tmp_path, settings, ran
):
    shutil.copytree(FIXTURE, tmp_path / "data")
    where = ("--data-dir", str(tmp_path / "data"))
    assert lines("jobs", "backup", *where) == ["first: snapshot abc123"]
    assert lines("jobs", "backup", *where) == [f"no backup: {backup.NOTHING_NEW}"]
    assert (
        document("jobs", "backup", "--all", *where)["copies"][0]["snapshot"] == "abc123"
    )
    assert lines("jobs", "backup", "--read", *where)[0].startswith(
        "every copy checked, and part "
    )
    assert len(ran.ran("restic", "check")) == 1
    assert invoke("jobs", "backup", "--all", "--read", *where).exit_code == 2


def test_backup_with_no_copy_named_fails_and_says_what_to_add(tmp_path):
    result = invoke("jobs", "backup", "--data-dir", str(tmp_path))
    assert result.exit_code == 1
    assert "add [jobs.backup.copies.<name>]" in result.output


def test_snapshots_lists_what_a_copy_holds_and_an_unknown_copy_fails(settings, ran):
    assert lines("jobs", "snapshots", "first") == [
        "abc123  2026-12-01T03:40:00Z  nightly"
    ]
    assert document("jobs", "snapshots", "first")[0]["id"] == "abc123"
    result = invoke("jobs", "snapshots", "second")
    assert result.exit_code == 1 and "no copy called 'second'" in result.output


def test_restore_proves_the_restored_store_and_refuses_latest(tmp_path, settings, ran):
    done = lines("jobs", "restore", "first", "abc123", str(tmp_path / "target"))
    assert done == [
        "first abc123: 6 captures and 0 digests restored; the store reads back"
    ]
    refused = invoke("jobs", "restore", "first", "latest", str(tmp_path / "other"))
    assert refused.exit_code == 1 and "a restore names its snapshot" in refused.output


def test_restore_exits_3_when_the_restored_store_does_not_read_back(
    tmp_path, settings, monkeypatch
):
    def restored(command, cwd=None, env=None):
        target = Path(command[command.index("--target") + 1])
        shutil.copytree(FIXTURE, target)
        record = next(target.glob("captures/warc/example/2026/12/*.warc.gz"))
        held = bytearray(record.read_bytes())
        held[len(held) // 2] ^= 0xFF
        record.write_bytes(bytes(held))
        return Done(0)

    monkeypatch.setattr(tools, "run", restored)
    said = document(
        "jobs", "restore", "first", "abc123", str(tmp_path / "target"), code=3
    )
    assert said["ok"] is False and said["restored"]["wrong"]


def test_drill_restores_the_newest_snapshot_proves_it_and_writes_it_down(
    tmp_path, settings, ran
):
    where = ("--data-dir", str(tmp_path / "data"))
    said = lines("jobs", "drill", "first", *where)
    assert said[0].startswith("drill: restored in ")
    assert (
        said[1]
        == "first abc123: 6 captures and 0 digests restored; the store reads back"
    )
    [line] = (tmp_path / "data" / "jobs" / "drills.jsonl").read_text().splitlines()
    assert (json.loads(line)["snapshot"], json.loads(line)["wrong"]) == ("abc123", [])
    none = invoke("jobs", "drill", "first", "--before", "2020-01-01", *where)
    assert (
        none.exit_code == 1
        and "holds no snapshot from before 2020-01-01T00:00:00Z" in none.output
    )


def test_reconcile_brings_in_a_folder_of_bucket_objects_and_exits_3_if_captures_differ(
    tmp_path,
):
    data = tmp_path / "data"
    test_reconcile.history(data)
    test_reconcile.put(tmp_path / "bucket", test_reconcile.listing("9.99"))
    where = ("--from", str(tmp_path / "bucket"), "--data-dir", str(data))
    assert lines("captures", "reconcile", *where) == [
        "second capture: 1 read; 1 imported, 0 the same, 0 differ, 0 this machine's "
        "only, 0 lost"
    ]
    assert document("captures", "reconcile", *where)["read"] == 0
    keep(
        data,
        TARGETS["cardkingdom"],
        test_reconcile.SLOT + timedelta(days=5, hours=1),
        test_reconcile.listing("5"),
    )
    test_reconcile.put(
        tmp_path / "bucket",
        test_reconcile.listing("7"),
        slot=test_reconcile.SLOT + timedelta(days=5),
    )
    said = lines("captures", "reconcile", *where, code=3)
    assert said[0].startswith(
        "notice: this machine and the second capture differ on cardkingdom pricelist"
    )


def test_reconcile_with_no_folder_and_no_remote_fails_and_says_what_to_set(tmp_path):
    result = invoke("captures", "reconcile", "--data-dir", str(tmp_path))
    assert result.exit_code == 1
    assert "set second_capture_remote" in result.output


def test_sizes_prints_each_sources_bytes_a_day_and_a_year_as_a_table(tmp_path):
    shutil.copytree(FIXTURE, tmp_path / "data")
    where = ("--data-dir", str(tmp_path / "data"))
    assert lines("captures", "sizes", *where) == [
        "| Source | Days | Kept a day | As served a day | Decoded a day | As served a "
        "year | Decoded a year |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
        "| example | 32.5 | 70 | 3 | 2 | 1,223 | 774 |",
        "| manabox | 1.0 | 377 | 0 | 0 | 0 | 0 |",
        "Bytes, measured over the attempts from 2026-10-31T23:30:00Z to "
        "2026-12-03T12:00:00Z.",
    ]
    [example, manabox] = document("captures", "sizes", *where)
    assert (example["source"], example["captures"], example["answers"]) == (
        "example",
        5,
        4,
    )
    assert (example["kept"], example["served"], example["decoded"]) == (2271, 109, 69)
    assert manabox["kept_a_day"] == 377
    assert document("captures", "sizes", "--since", "2027-01-01", *where) == []
