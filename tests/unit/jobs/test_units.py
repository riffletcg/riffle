"""The scheduler's units, written from the table, and the install that shows drift."""

import plistlib
from datetime import UTC, datetime, timedelta, timezone
from pathlib import Path

import pytest

from riffle.jobs import units
from riffle.jobs.tools import Done, Failed
from riffle.jobs.units import Change, Target
from tests.unit.jobs.support import NOW, Tools, table

PROGRAM = "/opt/riffle/bin/riffle"
DATA = Path("/srv/riffle data")


def machine(folder: Path, kind=units.SYSTEMD, system=True, data=DATA) -> Target:
    west = timezone(timedelta(hours=-5))
    return Target(
        kind, folder, PROGRAM, data, system, zone=lambda at: at.astimezone(west)
    )


def test_a_timer_job_gets_a_service_with_its_limit_its_account_and_only_its_secrets(
    tmp_path,
):
    made = units.render(table(tmp_path), machine(tmp_path))
    assert made["riffle-job-collect-one.service"].splitlines() == [
        "[Unit]",
        "Description=Riffle's job collect-one",
        "OnFailure=riffle-job-notify@collect-one.service",
        "",
        "[Service]",
        "Type=oneshot",
        "ExecStart=/opt/riffle/bin/riffle jobs run collect-one",
        'Environment="RIFFLE_DATA=/srv/riffle data"',
        "Environment=XDG_CONFIG_HOME=/etc",
        "TimeoutStartSec=630s",
        "User=riffle-collect",
        "Group=riffle",
        "UMask=0002",
        "LoadCredential=monitor:/etc/riffle/credentials/monitor-collect-one",
    ]
    assert made["riffle-job-collect-one.timer"].splitlines() == [
        "[Unit]",
        "Description=When Riffle's job collect-one runs",
        "",
        "[Timer]",
        "OnBootSec=60s",
        "OnUnitActiveSec=300s",
        "AccuracySec=1s",
        "",
        "[Install]",
        "WantedBy=timers.target",
    ]
    assert "riffle-job-collect-one.path" not in made


def test_a_job_that_follows_others_gets_a_path_unit_on_its_requests_and_its_retries(
    tmp_path,
):
    made = units.render(table(tmp_path), machine(tmp_path))
    assert "riffle-job-backup.timer" not in made
    path = made["riffle-job-backup.path"]
    assert "DirectoryNotEmpty=/srv/riffle data/jobs/requests/backup" in path
    assert "WantedBy=paths.target" in path
    service = made["riffle-job-backup.service"].splitlines()
    assert "Restart=on-failure" in service and "RestartSec=300s" in service
    assert "StartLimitBurst=3" in service
    # Three starts of an hour and thirty seconds each, and the waits between, fit in the
    # span.
    assert "StartLimitIntervalSec=11790s" in service
    assert (
        "LoadCredential=restic-password-first:/etc/riffle/credentials/restic-password-first"
        in service
    )
    assert not [line for line in service if "monitor-collect-one" in line]


def test_times_of_day_are_systemd_calendar_times_in_utc_made_up_after_a_missed_one(
    tmp_path,
):
    timer = units.render(table(tmp_path), machine(tmp_path))[
        "riffle-job-nightly.timer"
    ].splitlines()
    assert "OnCalendar=*-*-* 02:00:00 UTC" in timer
    assert "OnCalendar=Sun *-*-* 04:30:00 UTC" in timer
    assert "Persistent=true" in timer


def test_one_users_units_name_no_account_and_hand_over_no_secrets(tmp_path):
    made = units.render(table(tmp_path), machine(tmp_path, system=False))
    assert not [
        line
        for text in made.values()
        for line in text.splitlines()
        if line.startswith(("User=", "Load"))
    ]
    assert "XDG_CONFIG_HOME" not in "".join(made.values())


def test_the_notice_unit_is_one_template_that_tells_of_the_job_it_is_named_for(
    tmp_path,
):
    notify = units.render(table(tmp_path), machine(tmp_path))[
        "riffle-job-notify@.service"
    ]
    assert "ExecStart=/opt/riffle/bin/riffle jobs notify %i" in notify
    assert "LoadCredential=notify:/etc/riffle/credentials/notify" in notify
    assert "Environment=XDG_CONFIG_HOME=/etc" in notify


def test_a_launchd_job_uses_the_run_path_reports_its_own_failure_and_keeps_local_time(
    tmp_path,
):
    made = units.render(
        table(tmp_path), machine(tmp_path, units.LAUNCHD, system=False), on=NOW
    )
    assert sorted(made) == [
        f"gg.riffletcg.job.{name}.plist"
        for name in ("backup", "collect-one", "nightly")
    ]
    collect = plistlib.loads(made["gg.riffletcg.job.collect-one.plist"].encode())
    assert collect["ProgramArguments"] == [
        PROGRAM,
        "jobs",
        "run",
        "collect-one",
        "--notify",
    ]
    assert collect["StartInterval"] == 300
    assert collect["EnvironmentVariables"] == {"RIFFLE_DATA": str(DATA)}
    backup = plistlib.loads(made["gg.riffletcg.job.backup.plist"].encode())
    assert backup["QueueDirectories"] == ["/srv/riffle data/jobs/requests/backup"]
    nightly = plistlib.loads(made["gg.riffletcg.job.nightly.plist"].encode())
    # 02:00 UTC is 21:00 the day before, five hours west, so Sunday 04:30 UTC is
    # Saturday 23:30.
    assert nightly["StartCalendarInterval"] == [
        {"Hour": 21, "Minute": 0},
        {"Hour": 23, "Minute": 30, "Weekday": 6},
    ]


def test_check_shows_what_is_missing_what_differs_and_what_is_extra_and_changes_nothing(
    tmp_path,
):
    jobs = table(tmp_path)
    folder = tmp_path / "units"
    to = machine(folder)
    tools = Tools()
    assert {
        change.what for change in units.install(jobs, to, check=True, runner=tools)
    } == {units.MISSING}
    assert not folder.exists() and tools.calls == []
    units.install(jobs, to, runner=tools)
    assert units.install(jobs, to, check=True, runner=tools) == []
    (folder / "riffle-job-nightly.timer").write_text(
        "[Timer]\nOnCalendar=daily\n", encoding="utf-8"
    )
    (folder / "riffle-job-dropped.timer").write_text("[Timer]\n", encoding="utf-8")
    (folder / "riffle-job-backup.path").unlink()
    (folder / "another.service").write_text("not ours\n", encoding="utf-8")
    assert sorted(map(str, units.install(jobs, to, check=True, runner=tools))) == [
        "riffle-job-backup.path: missing",
        "riffle-job-dropped.timer: extra",
        "riffle-job-nightly.timer: different",
    ]


def test_install_writes_the_units_starts_the_timers_and_removes_a_dropped_jobs_units(
    tmp_path,
):
    jobs = table(tmp_path)
    folder = tmp_path / "units"
    to = machine(folder, system=False)
    folder.mkdir()
    (folder / "riffle-job-dropped.timer").write_text("[Timer]\n", encoding="utf-8")
    (folder / "another.service").write_text("not ours\n", encoding="utf-8")
    tools = Tools()
    done = units.install(jobs, to, runner=tools)
    assert Change("riffle-job-dropped.timer", units.REMOVED) in done
    assert Change("riffle-job-collect-one.timer", units.WRITTEN) in done
    assert sorted(path.name for path in folder.iterdir()) == sorted(
        [*units.render(jobs, to), "another.service"]
    )
    assert tools.calls == [
        ["systemctl", "--user", "disable", "--now", "riffle-job-dropped.timer"],
        ["systemctl", "--user", "daemon-reload"],
        [
            "systemctl",
            "--user",
            "enable",
            "--now",
            "riffle-job-collect-one.timer",
            "riffle-job-backup.path",
            "riffle-job-nightly.timer",
        ],
    ]


def test_an_install_the_scheduler_refuses_fails_with_what_it_said(tmp_path):
    tools = Tools((["daemon-reload"], Done(1, err="Failed to connect to bus\n")))
    with pytest.raises(
        Failed,
        match="systemctl daemon-reload failed with exit code 1: Failed to connect to "
        "bus",
    ):
        units.install(table(tmp_path), machine(tmp_path / "units"), runner=tools)


def test_a_launchd_install_loads_each_job_it_wrote_and_unloads_one_it_removed(tmp_path):
    folder = tmp_path / "agents"
    folder.mkdir()
    (folder / "gg.riffletcg.job.dropped.plist").write_text("", encoding="utf-8")
    (folder / "gg.riffletcg.riffle-sync.plist").write_text(
        "another scheduler's\n", encoding="utf-8"
    )
    tools = Tools()
    units.install(
        table(tmp_path), machine(folder, units.LAUNCHD, system=False), runner=tools
    )
    assert len(tools.ran("launchctl", "bootstrap")) == 3
    assert (
        next(call[-1].rsplit("/", 1)[-1] for call in tools.ran("bootout"))
        == "gg.riffletcg.job.dropped"
    )
    assert (folder / "gg.riffletcg.riffle-sync.plist").exists()
    assert not (folder / "gg.riffletcg.job.dropped.plist").exists()


def test_this_machine_is_described_with_its_scheduler_and_a_program_given_in_full(
    tmp_path,
):
    to = units.target(tmp_path, kind=units.SYSTEMD)
    assert (to.kind, to.data) == (units.SYSTEMD, tmp_path.resolve())
    assert to.folder.parts[-2:] == ("systemd", "user")
    assert units.target(tmp_path, kind=units.LAUNCHD).folder.name == "LaunchAgents"
    assert datetime(2026, 1, 1, tzinfo=UTC) == to.zone(datetime(2026, 1, 1, tzinfo=UTC))
