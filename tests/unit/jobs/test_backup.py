"""Backups to every copy, what a copy lacks, and a restore that proves itself."""

import json
import shutil
from datetime import date, timedelta
from pathlib import Path

import pytest

from riffle import captures
from riffle.common import files
from riffle.jobs import backup, tools
from riffle.jobs.settings import BadSettings, Copy, Settings
from riffle.jobs.tools import Done, Failed
from tests.unit.captures.support import FIXTURE, TARGETS, keep
from tests.unit.jobs.support import NOW, Tools

DAY = timedelta(days=1)
SUMMARY = json.dumps({"message_type": "summary", "snapshot_id": "abc123"})
RESTIC = shutil.which("restic")


def store(tmp_path: Path) -> Path:
    """Copy the fixture store into the test's data directory, with a day's digest."""
    data = tmp_path / "data"
    shutil.copytree(FIXTURE, data)
    captures.digests.write(date(2026, 12, 3), root=data)
    return data


def settings(tmp_path: Path, *names: str, **more) -> Settings:
    copies = tuple(
        Copy(name, tmp_path / f"{name}-repository", tmp_path / f"{name}-password")
        for name in names
    )
    return Settings(copies=copies, **more)


def restic(*rules) -> Tools:
    return Tools(*rules, (["restic", "backup"], Done(0, out=f"{{}}\n{SUMMARY}\n")))


def test_a_backup_copies_the_stores_the_state_and_the_digests_to_every_copy(tmp_path):
    data = store(tmp_path)
    (data / "state" / "example").mkdir(parents=True)
    run = restic()
    done = backup.backup(
        settings(tmp_path, "first", "second"), root=data, now=NOW, runner=run
    )
    assert [(copied.copy, copied.snapshot, copied.at) for copied in done.copies] == [
        ("first", "abc123", NOW),
        ("second", "abc123", NOW),
    ]
    assert run.calls[0] == [
        "restic",
        "--repository-file",
        str(tmp_path / "first-repository"),
        "--password-file",
        str(tmp_path / "first-password"),
        "backup",
        "--json",
        "--time",
        NOW.astimezone().strftime("%Y-%m-%d %H:%M:%S"),
        "--tag",
        "collect",
        "captures",
        "captures-private",
        "captures-owner",
        "state",
        "digests",
    ]
    assert run.calls[1][2] == str(tmp_path / "second-repository")
    held = backup.last(files.layout(data), "first")
    assert (held["snapshot"], held["at"], held["tag"]) == (
        "abc123",
        "2026-12-02T12:00:00Z",
        "collect",
    )
    assert held["journals"] == backup.journals(data)
    assert len(held["journals"]) == 5


def test_a_backup_with_nothing_new_since_every_copys_last_is_skipped(tmp_path):
    data = store(tmp_path)
    held = settings(tmp_path, "first", "second")
    backup.backup(held, root=data, runner=restic())
    again = restic()
    assert backup.backup(held, root=data, runner=again).skipped == backup.NOTHING_NEW
    assert again.calls == []
    keep(data, TARGETS["cardkingdom"], NOW)
    assert len(backup.backup(held, root=data, runner=again).copies) == 2


def test_a_copy_that_fails_does_not_stop_the_others_and_the_failure_names_it(tmp_path):
    data = store(tmp_path)
    held = settings(tmp_path, "first", "second")
    run = restic(
        (
            ["restic", str(tmp_path / "first-repository")],
            Done(1, err="Fatal: unable to open repository\n"),
        )
    )
    with pytest.raises(
        Failed, match=r"the backup to first failed .*unable to open repository"
    ):
        backup.backup(held, root=data, runner=run)
    layout = files.layout(data)
    assert (
        backup.last(layout, "first"),
        backup.last(layout, "second")["snapshot"],
    ) == ({}, "abc123")
    # The next run still has something to copy, since one copy is behind.
    assert [
        copied.copy for copied in backup.backup(held, root=data, runner=restic()).copies
    ] == [
        "first",
        "second",
    ]


def test_a_backup_that_names_no_snapshot_is_a_failure(tmp_path):
    with pytest.raises(Failed, match="named no snapshot"):
        backup.backup(settings(tmp_path, "first"), root=store(tmp_path), runner=Tools())


def test_with_no_copy_named_there_is_nowhere_to_back_up_to(tmp_path):
    with pytest.raises(BadSettings, match="no copy"):
        backup.backup(Settings(), root=store(tmp_path), runner=Tools())


def test_the_nightly_backup_takes_all_that_cannot_be_made_again_and_the_folders_added(
    tmp_path,
):
    data = store(tmp_path)
    for name in ("builds", "parsed", "pictures", "jobs", "pipeline", "drill", "second"):
        (data / name).mkdir()
    run = restic()
    backup.backup(
        settings(tmp_path, "first", also=(tmp_path / "curation",)),
        root=data,
        everything=True,
        runner=run,
    )
    [call] = run.ran("backup")
    assert call[call.index("--tag") + 1] == "nightly"
    assert call[call.index("nightly") + 1 :] == [
        "captures",
        "captures-owner",
        "captures-private",
        "digests",
        "jobs",
        "pipeline",
        str(tmp_path / "curation"),
    ]


def test_on_a_dataset_a_backup_reads_a_snapshot_taken_for_it_and_destroys_it_after(
    tmp_path,
):
    mount = tmp_path / "tank"
    data = mount / "riffle"
    mount.mkdir()
    shutil.copytree(FIXTURE, data)
    view = mount / ".zfs" / "snapshot" / "riffle-backup"
    where = []

    def snapshot(command, cwd):
        shutil.copytree(mount, view, ignore=shutil.ignore_patterns(".zfs"))
        return Done(0)

    def backed(command, cwd):
        where.append(cwd)
        return Done(0, out=SUMMARY)

    run = Tools(
        (["zfs", "snapshot"], snapshot),
        (["zfs", "get", "mountpoint"], Done(0, out=f"{mount}\n")),
        (["restic", "backup"], backed),
    )
    backup.backup(
        settings(tmp_path, "first", dataset="tank/data"), root=data, runner=run
    )
    assert where == [view / "riffle"]
    assert [call[:2] + call[-1:] for call in run.calls if call[0] == "zfs"] == [
        ["zfs", "destroy", "tank/data@riffle-backup"],
        ["zfs", "snapshot", "tank/data@riffle-backup"],
        ["zfs", "get", "tank/data"],
        ["zfs", "destroy", "tank/data@riffle-backup"],
    ]


def test_a_data_directory_that_is_not_on_the_dataset_named_is_refused(tmp_path):
    run = Tools((["zfs", "get"], Done(0, out="/somewhere/else\n")))
    with pytest.raises(BadSettings, match="is not on the dataset tank/data"):
        backup.backup(
            settings(tmp_path, "first", dataset="tank/data"),
            root=store(tmp_path),
            runner=run,
        )
    assert run.calls[-1] == ["zfs", "destroy", "tank/data@riffle-backup"]


def test_what_a_copy_lacks_is_every_capture_kept_since_it_was_taken(tmp_path):
    data = store(tmp_path)
    layout = files.layout(data)
    before = len(
        [
            line
            for name in backup.journals(data)
            for line in (data / name).read_text().splitlines()
        ]
    )
    assert backup.unprotected(layout, "first")[0] == before
    backup.backup(settings(tmp_path, "first"), root=data, runner=restic())
    assert backup.unprotected(layout, "first") == (0, None)
    keep(data, TARGETS["cardkingdom"], NOW + DAY)
    keep(data, TARGETS["cardkingdom"], NOW + 2 * DAY, b'{"meta": {}, "data": [1]}')
    assert backup.unprotected(layout, "first") == (2, NOW + DAY)
    assert backup.unprotected(layout, "second")[0] == before + 2


def test_the_weekly_reading_reads_one_part_in_twelve_and_twelve_weeks_read_them_all(
    tmp_path,
):
    data = store(tmp_path)
    held = settings(tmp_path, "first", "second")
    parts = []
    for week in range(12):
        run = Tools()
        parts.append(
            backup.read_back(held, root=data, now=NOW + week * 7 * DAY, runner=run)
        )
        assert [call[-2:] for call in run.calls] == [
            ["check", f"--read-data-subset={parts[-1]}/12"]
        ] * 2
    assert sorted(parts) == list(range(1, 13))
    assert files.read_json(data / "jobs" / "backup" / "read.json")["part"] == parts[-1]


def test_a_reading_that_finds_damage_fails_with_what_restic_said(tmp_path):
    run = Tools((["check"], Done(1, err="Fatal: repository contains errors\n")))
    with pytest.raises(
        Failed,
        match="restic --repository-file failed with exit code 1: Fatal: repository",
    ):
        backup.read_back(settings(tmp_path, "first"), root=tmp_path, runner=run)


def test_the_daily_snapshot_is_taken_once_and_the_ones_older_than_a_month_are_destroyed(
    tmp_path,
):
    listed = "\n".join(
        [
            "tank/data@riffle-daily-20261030",
            "tank/data@riffle-daily-20261101",
            "tank/data@riffle-daily-20261102",
            "tank/data@riffle-daily-20261201",
            "tank/data@by-hand",
            "tank/data@riffle-daily-keep",
        ]
    )
    run = Tools((["zfs", "list"], Done(0, out=listed + "\n")))
    today, old = backup.daily(Settings(dataset="tank/data"), now=NOW, runner=run)
    assert today == "tank/data@riffle-daily-20261202"
    assert old == ["tank/data@riffle-daily-20261030", "tank/data@riffle-daily-20261101"]
    assert [call for call in run.calls if call[1] == "snapshot"] == [
        ["zfs", "snapshot", today]
    ]
    assert [call[-1] for call in run.ran("zfs", "destroy")] == old
    again = Tools((["zfs", "list"], Done(0, out=today + "\n")))
    backup.daily(Settings(dataset="tank/data"), now=NOW, runner=again)
    assert [call for call in again.calls if call[1] == "snapshot"] == []
    with pytest.raises(BadSettings, match="no ZFS dataset"):
        backup.daily(Settings(), runner=Tools())


def test_a_restore_names_its_snapshot_and_writes_only_into_an_empty_folder(tmp_path):
    held = settings(tmp_path, "first")
    with pytest.raises(BadSettings, match="names its snapshot"):
        backup.restore(held, "first", "latest", tmp_path / "target", runner=Tools())
    (tmp_path / "full").mkdir()
    (tmp_path / "full" / "a-file").write_text("here\n")
    with pytest.raises(Failed, match="holds something already"):
        backup.restore(held, "first", "abc123", tmp_path / "full", runner=Tools())
    with pytest.raises(BadSettings, match="no copy called 'third'"):
        backup.restore(held, "third", "abc123", tmp_path / "target", runner=Tools())


def test_a_restored_store_that_does_not_read_back_is_found_by_record_and_by_digest(
    tmp_path,
):
    data = store(tmp_path)

    def damaged(command, cwd):
        target = Path(command[command.index("--target") + 1])
        shutil.copytree(data, target)
        journal = next(target.glob("captures/index/example/2026/12.journal"))
        journal.write_text(
            journal.read_text().replace('"status": "200"', '"status": "201"')
        )
        return Done(0)

    done = backup.restore(
        settings(tmp_path, "first"),
        "first",
        "abc123",
        tmp_path / "target",
        runner=Tools((["restore"], damaged)),
    )
    assert not done.ok
    assert any("have changed" in line for line in done.wrong)


needs_restic = pytest.mark.skipif(RESTIC is None, reason="restic is not installed")


def repositories(tmp_path: Path, *names: str) -> Settings:
    """Make a local restic repository for each copy, as a remote one is made once."""
    held = settings(tmp_path, *names)
    for copy in held.copies:
        copy.repository_file.write_text(str(tmp_path / f"{copy.name}-repo") + "\n")
        copy.password_file.write_text("a password only this test knows\n")
        words = [
            "--repository-file",
            str(copy.repository_file),
            "--password-file",
            str(copy.password_file),
        ]
        tools.must(tools.run, ["restic", *words, "init"])
    return held


@needs_restic
def test_with_restic_itself_a_backup_restores_and_a_drill_proves_it_by_fsck_and_digest(
    tmp_path,
):
    data = store(tmp_path)
    held = repositories(tmp_path, "first")
    layout = files.layout(data)
    first = backup.backup(held, root=data, now=NOW).copies[0]
    keep(data, TARGETS["cardkingdom"], NOW + DAY)
    second = backup.backup(held, root=data, now=NOW + DAY).copies[0]
    listed = backup.snapshots(held, "first")
    assert [one.id for one in listed] == [first.snapshot, second.snapshot]
    assert listed[0].tags == ("collect",)

    early = backup.restore(held, "first", first.snapshot, tmp_path / "early")
    assert (early.ok, early.digests) == (True, 1)
    assert early.captures == captures.fsck(root=data).captures - 1
    assert captures.fsck(root=tmp_path / "early").ok

    done = backup.drill(held, "first", root=data, now=NOW + 2 * DAY)
    assert done.restored.ok and done.restored.snapshot == second.snapshot
    assert done.restored.captures == captures.fsck(root=data).captures
    assert not (data / "drill").exists()
    [stands] = backup.standing(held, layout)
    assert (stands.snapshot, stands.waiting, stands.at) == (
        second.snapshot,
        0,
        NOW + DAY,
    )
    assert (
        stands.drilled["wrong"] == [] and stands.drilled["at"] == "2026-12-04T12:00:00Z"
    )
    with pytest.raises(
        Failed, match="holds no snapshot from before 2020-01-01T00:00:00Z"
    ):
        backup.drill(
            held,
            "first",
            before=NOW.replace(year=2020, month=1, day=1, hour=0),
            root=data,
        )
    assert backup.read_back(held, root=data, now=NOW) in range(1, 13)
