"""The launchd schedule, tested without launchd: a fake `launchctl` records calls."""

import json
import plistlib
import subprocess
import sys
from datetime import UTC, datetime
from pathlib import Path

import pytest

from riffle import config, times
from riffle.ops import schedule as sched
from riffle.ops.schedule import jobs
from tests.conftest import PRINT, FakeLaunchctl, invoke
from tests.ops.conftest import POSTGRES, job_log, sync_run


@pytest.fixture(autouse=True)
def mac(monkeypatch):
    """Run schedule commands as on a Mac wherever tests run: launchd is macOS's."""
    monkeypatch.setattr(sys, "platform", "darwin")


# ---- times ---------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("07:00", (7, 0)),
        ("7:00", (7, 0)),
        ("00:00", (0, 0)),
        ("23:59", (23, 59)),
        ("19:30", (19, 30)),
        (" 08:15 ", (8, 15)),
    ],
)
def test_parse_time_accepts_24_hour(text, expected):
    assert sched.parse_time(text) == expected


@pytest.mark.parametrize(
    "text",
    [
        "7pm",
        "7:00 PM",
        "24:00",
        "12:60",
        "25:00",
        "7",
        "07:5",
        "",
        "ab:cd",
        "-1:00",
    ],
)
def test_parse_time_rejects(text):
    with pytest.raises(ValueError, match=r"isn't a 24-hour HH:MM time|is out of range"):
        sched.parse_time(text)


def test_parse_times_sorts_and_dedupes():
    assert sched.parse_times(["19:30", "07:00", "7:00"]) == [(7, 0), (19, 30)]
    with pytest.raises(ValueError, match="at least one"):
        sched.parse_times([])


@pytest.mark.parametrize(
    ("now", "expected"),
    [
        pytest.param(
            datetime(2026, 9, 21, 6, 59, tzinfo=UTC),
            datetime(2026, 9, 21, 7, 0, tzinfo=UTC),
            id="later today",
        ),
        pytest.param(
            datetime(2026, 9, 21, 7, 0, tzinfo=UTC),
            datetime(2026, 9, 21, 19, 30, tzinfo=UTC),
            id="exactly at a time: that one's gone",
        ),
        pytest.param(
            datetime(2026, 9, 21, 20, 0, tzinfo=UTC),
            datetime(2026, 9, 22, 7, 0, tzinfo=UTC),
            id="tomorrow",
        ),
        pytest.param(
            datetime(2026, 12, 31, 23, 0, tzinfo=UTC),
            datetime(2027, 1, 1, 7, 0, tzinfo=UTC),
            id="across a year",
        ),
    ],
)
def test_next_run(now, expected):
    assert sched.next_run([(7, 0), (19, 30)], now) == expected


def test_next_run_with_no_times():
    assert sched.next_run([], datetime(2026, 9, 21, tzinfo=UTC)) is None


# ---- plist ---------------------------------------------------------------------


def test_build_uses_absolute_paths_and_every_time(tmp_path):
    d = sched.build(
        [(7, 0), (19, 30)], tmp_path / "bin" / "riffle", tmp_path / "sync.log"
    )
    assert d["Label"] == sched.LABEL
    assert d["ProgramArguments"] == [str(tmp_path / "bin" / "riffle"), "sync"]
    assert d["StartCalendarInterval"] == [
        {"Hour": 7, "Minute": 0},
        {"Hour": 19, "Minute": 30},
    ]
    assert d["StandardOutPath"] == d["StandardErrorPath"] == str(tmp_path / "sync.log")
    assert "~" not in plistlib.dumps(d).decode()


def test_read_times_handles_old_single_dict_and_missing(tmp_path):
    p = tmp_path / "x.plist"
    assert sched.read_times(p) == []
    p.write_bytes(
        plistlib.dumps({"StartCalendarInterval": {"Hour": 7, "Minute": 0}})
    )  # what v0.2.0 wrote
    assert sched.read_times(p) == [(7, 0)]
    p.write_bytes(
        plistlib.dumps(
            {"StartCalendarInterval": [{"Hour": 19, "Minute": 5}, {"Hour": 6}]}
        )
    )
    assert sched.read_times(p) == [(6, 0), (19, 5)]


def test_parse_print_takes_the_job_state_not_the_trigger_state():
    info = sched.parse_print(PRINT)
    assert info == {
        "state": "not running",
        "runs": "3",
        "last exit code": "0",
    }


# ---- install / status / remove ------------------------------------------------


def _plist(tmp_path):
    return tmp_path / "LaunchAgents" / f"{sched.LABEL}.plist"


def test_install_writes_loads_and_replaces(tmp_path, data_dir):
    path = _plist(tmp_path)
    lc = FakeLaunchctl(print_out=PRINT)
    sched.install([(7, 0)], exe=tmp_path / "riffle", run=lc, path=path)
    assert lc.calls == ["bootout", "bootstrap"] and lc.loaded
    assert data_dir.is_dir()  # log dir exists before launchd needs it

    sched.install(
        [(6, 0), (18, 0)], exe=tmp_path / "riffle", run=lc, path=path
    )  # set again = replace
    assert sched.read_times(path) == [(6, 0), (18, 0)]
    assert lc.calls[-2:] == ["bootout", "bootstrap"]

    st = sched.status(run=lc, path=path)
    assert (st.installed, st.loaded, st.times) == (True, True, [(6, 0), (18, 0)])
    assert (st.runs, st.last_exit) == ("3", "0")


def test_install_reports_bootstrap_failure(tmp_path):
    path = _plist(tmp_path)
    with pytest.raises(RuntimeError, match="bootstrap failed"):
        sched.install(
            [(7, 0)],
            exe=tmp_path / "riffle",
            run=FakeLaunchctl(bootstrap_rc=5),
            path=path,
        )
    assert path.exists()  # written, just not loaded


def test_status_when_written_but_never_loaded(tmp_path):
    """The exact v0.2.0 bug: a plist on disk that launchd never heard of."""
    path = _plist(tmp_path)
    path.parent.mkdir(parents=True)
    path.write_bytes(
        plistlib.dumps(sched.build([(7, 0)], tmp_path / "riffle", tmp_path / "log"))
    )
    st = sched.status(run=FakeLaunchctl(loaded=False), path=path)
    assert st.installed and not st.loaded and st.runs is None


def test_remove(tmp_path):
    path = _plist(tmp_path)
    lc = FakeLaunchctl()
    sched.install([(7, 0)], exe=tmp_path / "riffle", run=lc, path=path)
    assert sched.remove(run=lc, path=path) is True
    assert not path.exists() and not lc.loaded
    assert (
        sched.remove(run=lc, path=path) is False
    )  # nothing left: says so, doesn't crash


# ---- the trickle job -------------------------------------------------------------


def test_the_trickle_job_runs_every_ten_minutes(tmp_path):
    d = sched.build(
        [], tmp_path / "riffle", tmp_path / "mtgo-trickle.log", sched.TRICKLE
    )
    assert (d["Label"], d["StartInterval"]) == ("gg.riffletcg.riffle-mtgo", 600)
    assert d["ProgramArguments"] == [str(tmp_path / "riffle"), "mtgo", "trickle"]
    assert "StartCalendarInterval" not in d


def test_the_trickle_job_installs_and_goes_beside_the_sync_job(tmp_path):
    fake = FakeLaunchctl()
    path = sched.install([], exe=tmp_path / "riffle", run=fake, job=sched.TRICKLE)
    assert (
        path
        == Path.home() / "Library" / "LaunchAgents" / "gg.riffletcg.riffle-mtgo.plist"
    )
    assert plistlib.loads(path.read_bytes())["StartInterval"] == 600
    assert sched.log_path(sched.TRICKLE).name == "mtgo-trickle.log"
    assert sched.status(run=fake, job=sched.TRICKLE).loaded
    assert sched.remove(run=fake, job=sched.TRICKLE) and not path.exists()


def test_the_schedule_commands_show_and_manage_the_trickle_job(launchd_cli):
    run = launchd_cli(FakeLaunchctl(print_out=PRINT))
    shown = run("schedule", "trickle")
    assert (
        "every      10 minutes: riffle mtgo trickle" in shown
        and "loaded     yes" in shown
    )
    both = run("schedule")
    assert both.index("gg.riffletcg.riffle-sync") < both.index(
        "gg.riffletcg.riffle-mtgo"
    )  # the fake loads any label
    assert (
        run("schedule", "trickle", "--remove") == "removed gg.riffletcg.riffle-mtgo\n"
    )
    assert "no trickle job — start one with: riffle schedule trickle" in run("schedule")
    assert run("schedule", "trickle", "--remove") == "no trickle job to remove\n"


def sync_show(launchd_cli, fake):
    """The sync job installed at 07:00 and 16:00 with launchctl faked.

    It gives `riffle schedule show`'s output.
    """
    run = launchd_cli(fake)
    sched.install([(7, 0), (16, 0)])
    return lambda: run("schedule", "show")


def test_the_sync_job_shows_its_times_and_next_run_with_the_mac_s_zone(
    launchd_cli, monkeypatch, denver
):
    show = sync_show(launchd_cli, FakeLaunchctl(print_out=PRINT))
    monkeypatch.setattr(
        times, "now", lambda: datetime(2026, 9, 28, 9, 41, tzinfo=UTC)
    )  # 03:41 in Denver
    shown = show()
    assert "  times      07:00, 16:00  (24-hour, daily, the Mac's time: MDT)" in shown
    assert "  next run   Mon 2026-09-28 07:00 MDT" in shown


# ---- the watch jobs, one per store ------------------------------------------------


def test_a_store_s_watch_job_runs_every_five_minutes(tmp_path):
    job = sched.watch_job("manapool")
    d = sched.build([], tmp_path / "riffle", tmp_path / "watch-manapool.log", job)
    assert (d["Label"], d["StartInterval"]) == (
        "gg.riffletcg.riffle-watch-manapool",
        300,
    )
    assert d["ProgramArguments"] == [str(tmp_path / "riffle"), "watch", "manapool"]
    assert sched.log_path(job).name == "watch-manapool.log"


def test_the_schedule_commands_install_show_and_remove_a_watch_job_per_store(
    launchd_cli,
):
    run = launchd_cli(FakeLaunchctl(print_out=PRINT))
    stores = [
        "cardkingdom",
        "manapool",
        "cardmarket",
        "tcgcsv",
        "mtgjson",
        "goatbots",
        "scryfall",
    ]
    labels = [f"gg.riffletcg.riffle-watch-{store}" for store in stores]
    shown = run("schedule", "watch")
    assert [shown.index(label) for label in labels] == sorted(
        shown.index(label) for label in labels
    )
    assert (
        "every      5 minutes: riffle watch tcgcsv" in shown
        and "loaded     yes" in shown
    )
    agents = Path.home() / "Library" / "LaunchAgents"
    assert sorted(p.name for p in agents.iterdir()) == sorted(
        f"{label}.plist" for label in labels
    )
    every = run("schedule")
    assert (
        every.index("riffle-mtgo")
        < every.index("riffle-watch-cardkingdom")
        < every.index("riffle-watch-tcgcsv")
        < every.index("riffle-watch-goatbots")
        < every.index("riffle-watch-scryfall")
    )
    assert run("schedule", "watch", "--remove") == "".join(
        f"removed {label}\n" for label in labels
    )
    assert "no cardkingdom watch job — start one with: riffle schedule watch" in run(
        "schedule"
    )
    assert run("schedule", "watch", "--remove") == "".join(
        f"no {label} to remove\n" for label in labels
    )


def test_a_watch_job_launchd_won_t_load_is_an_error(launchd_cli, plain):
    run = launchd_cli(FakeLaunchctl(bootstrap_rc=5))
    said = "but launchctl bootstrap failed: Bootstrap failed: 5: Input/output error"
    assert said in plain(run("schedule", "watch"))


# ---- what each job's log
# says -------------------------------------------------------------

WATCH_RUN = (
    "2026-10-17 22:02:03 UTC  riffle watch manapool\n22:14:10  exited 1 after 12m 07s\n"
)
MANAPOOL_FAILED = (
    "2026-10-18 02:08:10 UTC  riffle watch manapool\n"
    "02:17:40  ! Mana Pool variants: HTTP 503\n"
    "1 step failed: Mana Pool variants\n"
    "02:17:41  exited 1 after 9m 31s\n"
    "2026-10-19 06:08:10 UTC  riffle watch manapool\n"
    "06:17:40  ! Mana Pool singles: download interrupted after 25,615 bytes (The read "
    "operation timed out)\n"
    "06:17:46  ! Mana Pool sealed: not asked: Mana Pool gave no answer\n"
    "2 steps failed: Mana Pool singles, Mana Pool sealed\n"
    "06:17:46  exited 1 after 9m 36s\n"
)


def test_schedule_show_says_how_each_job_s_newest_run_ended_and_when_the_next_is_due(
    launchd_cli, denver
):
    run = launchd_cli(FakeLaunchctl(print_out=PRINT))
    run("schedule", "watch")
    job_log(sched.watch_job("manapool"), WATCH_RUN)
    job_log(
        sched.watch_job("tcgcsv"), "2026-10-17 22:02:03 UTC  riffle watch tcgcsv\n"
    )  # killed, or running
    shown = run("schedule", "show")
    assert (
        "  last run   Sat 2026-10-17 16:02 MDT: exited 1 after 12m 07s\n"
        "  next run   about Sat 2026-10-17 16:07 MDT\n"
    ) in shown
    assert (
        "  last run   Sat 2026-10-17 16:02 MDT: exit unknown\n  next run   about Sat "
        "2026-10-17 16:07 MDT\n"
    ) in shown
    assert (
        "  last run   none in the log\n  loaded     yes\n" in shown
    )  # no run yet: no next run either


def test_schedule_show_names_the_sync_failing_run_after_run_until_a_run_passes(
    launchd_cli, denver
):
    show = sync_show(launchd_cli, FakeLaunchctl(print_out=PRINT))
    job_log(sched.SYNC, "".join(sync_run(k) for k in range(10)))
    shown = show()
    assert "  last run   Sat 2026-10-17 16:02 MDT: exited 1 after 1.2s\n" in shown
    assert (
        "  failing    the 10th run in a row, the last Sat 2026-10-17 16:02 MDT: "
        f"{POSTGRES}\n" in shown
    )
    job_log(sched.SYNC, sync_run(9))
    assert (
        f"  failing    the last run, Sat 2026-10-17 16:02 MDT: {POSTGRES}\n" in show()
    )
    job_log(sched.SYNC, "".join(sync_run(k) for k in range(10)) + sync_run(10, 0))
    assert "failing" not in show()


def test_schedule_show_counts_each_job_s_steps_failed_in_the_last_24_hours(
    launchd_cli, monkeypatch, denver
):
    run = launchd_cli(FakeLaunchctl(print_out=PRINT))
    monkeypatch.setattr(times, "now", lambda: datetime(2026, 10, 19, 8, 30, tzinfo=UTC))
    run("schedule", "watch")
    job_log(sched.watch_job("manapool"), MANAPOOL_FAILED)
    job_log(
        sched.watch_job("tcgcsv"),
        "2026-10-19 02:00:10 UTC  riffle watch tcgcsv\n02:05:00  ! tcgcsv fab: HTTP "
        "503\n"
        "1 step failed: tcgcsv fab\n02:05:01  exited 1 after 4m 51s\n",
    )
    shown = run("schedule", "show")
    assert (
        "  failed     2 steps in the last 24 h, the last Mon 2026-10-19 00:17 MDT: "
        "Mana Pool sealed: not asked: Mana Pool gave no answer\n"
    ) in shown
    assert (
        "  failed     1 step in the last 24 h, the last Sun 2026-10-18 20:05 MDT: "
        "tcgcsv fab: HTTP 503\n" in shown
    )


def test_schedule_show_says_when_a_job_s_log_can_t_be_read_and_still_exits_0(
    launchd_cli, unreadable
):
    launchd_cli(FakeLaunchctl(print_out=PRINT))("schedule", "watch")
    path = unreadable(job_log(sched.watch_job("manapool"), WATCH_RUN))
    result = invoke("schedule", "show")
    assert result.exit_code == 0, result.output
    assert (
        f"  log        {path}: unreadable (Permission denied); failures in the last 24 "
        "h unknown\n" in result.output
    )
    assert f"  log        {path}\n" not in result.output


def test_schedule_show_as_json_says_what_each_job_s_scheduler_and_log_say(
    launchd_cli, monkeypatch, denver
):
    run = launchd_cli(FakeLaunchctl(print_out=PRINT))
    monkeypatch.setattr(times, "now", lambda: datetime(2026, 10, 19, 8, 30, tzinfo=UTC))
    run("schedule", "watch")
    job_log(sched.watch_job("manapool"), MANAPOOL_FAILED)
    shown = {
        each["job"]["label"]: each
        for each in json.loads(run("schedule", "show", "--json"))
    }
    manapool = shown[sched.watch_job("manapool").label]
    assert (
        manapool["status"]["loaded"],
        manapool["in_a_row"],
        len(manapool["failed"]),
    ) == (True, 2, 2)
    assert (
        manapool["failing"]["last"]
        == "2 steps failed: Mana Pool singles, Mana Pool sealed"
    )
    assert shown[sched.LABEL]["newest"] is None


def test_schedule_show_says_what_the_log_says_of_a_job_launchd_hasn_t_loaded(
    launchd_cli, denver
):
    fake = FakeLaunchctl(print_out=PRINT)
    show = sync_show(launchd_cli, fake)
    sched.install([], job=sched.watch_job("manapool"))
    job_log(sched.SYNC, sync_run(0) + sync_run(1))
    job_log(sched.watch_job("manapool"), WATCH_RUN)
    fake.loaded = False
    shown = show()
    assert (
        "  loaded     NO — reload with: riffle schedule set 07:00 16:00\n"
        "  failing    the 2nd run in a row, the last Tue 2026-10-13 16:02 MDT: "
        f"{POSTGRES}\n"
    ) in shown
    assert (
        "  loaded     NO — reload with: riffle schedule watch\n"
        "  failing    the last run, Sat 2026-10-17 16:02 MDT\n"
    ) in shown


# ---- telling the owner a run
# failed ----------------------------------------------------


def notify(command: str = '["tell-me", "--now"]') -> None:
    with config.config_path().open("a", encoding="utf-8") as f:
        f.write(f"notify = {command}\n")


class Teller:
    """The notice command: records each call, and exits as told."""

    def __init__(self, code: int = 0, stderr: str = ""):
        self.calls: list[list[str]] = []
        self.code, self.stderr = code, stderr

    def __call__(self, args: list[str]) -> subprocess.CompletedProcess:
        self.calls.append(args)
        return subprocess.CompletedProcess(args, self.code, "", self.stderr)


def test_a_failed_run_tells_the_owner_once_and_again_only_after_a_clean_run(data_dir):
    notify()
    tell, watch = Teller(), "riffle watch manapool"
    assert jobs.ended(watch, 1, ["Mana Pool singles", "Mana Pool sealed"], tell) is None
    assert jobs.ended(watch, 1, ["Mana Pool singles"], tell) is None
    assert jobs.ended("riffle sync", 2, [], tell) is None
    # The second failed watch said nothing; the sync's failure is its own.
    assert tell.calls == [
        [
            "tell-me",
            "--now",
            "riffle watch manapool exited 1: Mana Pool singles, Mana Pool sealed "
            "failed",
        ],
        ["tell-me", "--now", "riffle sync exited 2"],
    ]
    assert sorted(path.name for path in (data_dir / "failing").iterdir()) == [
        "riffle-sync",
        "riffle-watch-manapool",
    ]
    assert jobs.ended(watch, 0, [], tell) is None
    assert jobs.ended(watch, 1, ["Mana Pool singles"], tell) is None
    assert tell.calls[2:] == [
        ["tell-me", "--now", f"{watch} exited 1: Mana Pool singles failed"]
    ]


def test_a_failed_run_tells_no_one_when_no_command_is_set(data_dir):
    tell = Teller()
    assert jobs.ended("riffle sync", 1, ["network"], tell) is None
    assert tell.calls == [] and not (data_dir / "failing").exists()


def raising(error: Exception):
    def run(args):
        raise error

    return run


@pytest.mark.parametrize(
    ("run", "why"),
    [
        (Teller(3, "no route to host\n"), "tell-me exited 3: no route to host"),
        (
            raising(FileNotFoundError(2, "No such file or directory", "tell-me")),
            "No such file or directory",
        ),
        (
            raising(subprocess.TimeoutExpired(["tell-me"], 60)),
            "timed out after 60 seconds",
        ),
    ],
    ids=["it exits 3", "no such command", "it never ends"],
)
def test_a_notice_that_can_t_be_sent_says_why_and_is_sent_by_the_next_failed_run(
    run, why
):
    notify()
    unsent = jobs.ended("riffle sync", 1, ["network"], run)
    assert unsent is not None and why in unsent
    tell = Teller()
    assert (
        jobs.ended("riffle sync", 1, ["network"], tell) is None and len(tell.calls) == 1
    )
