"""The hosted monitor's pings and the notice that a job failed."""

import pytest

from riffle.common import files
from riffle.jobs import log, monitor, settings
from riffle.jobs.log import Run
from riffle.jobs.monitor import Monitor
from tests.unit.jobs.support import MINUTE, NOW, table

CHECK = "https://monitor.example/ping/abc"
TOPIC = "https://push.example/a-topic"


class Post:
    """Somewhere to post that keeps what arrives and refuses addresses it is told to."""

    def __init__(self, *down: str) -> None:
        self.down = down
        self.posted: list[tuple[str, str]] = []

    def __call__(self, address: str, body: bytes) -> None:
        if address.startswith(self.down) and self.down:
            raise OSError(f"{address} did not answer")
        self.posted.append((address, body.decode()))


def failed(tmp_path, outcome=log.FAILED, code=1):
    log.record(
        Run("backup", NOW, NOW + MINUTE, outcome, code, "no space left"), root=tmp_path
    )


def test_with_no_settings_nothing_is_pinged_and_nothing_is_told():
    post = Post()
    quiet = Monitor(settings.read(None), post)
    assert (quiet.ping("backup"), quiet.tell("a notice"), post.posted) == ("", "", [])


def test_a_ping_that_does_not_arrive_gives_the_reason_without_the_address():
    why = Monitor(settings.Settings(monitor={"backup": CHECK}), Post(CHECK)).ping(
        "backup", monitor.START
    )
    assert why == "the address did not answer"


def test_only_an_https_address_is_posted_to():
    with pytest.raises(OSError, match="only an https address"):
        monitor.post("http://monitor.example/ping", b"")
    with pytest.raises(OSError, match="only an https address"):
        monitor.post("file:///etc/passwd", b"")


def test_a_check_address_can_be_read_from_a_file_the_unit_is_handed(
    tmp_path, monkeypatch
):
    (tmp_path / "monitor").write_text(CHECK + "\n", encoding="utf-8")
    monkeypatch.setenv("CREDENTIALS_DIRECTORY", str(tmp_path))
    held = settings.read(
        {"monitor_file": "$CREDENTIALS_DIRECTORY/monitor", "notify_url_file": "~/none"}
    )
    assert (held.check("backup"), held.notify_url) == (CHECK, "")


def test_the_notice_address_s_old_name_is_still_read_and_named_as_deprecated():
    old = {"notify": TOPIC}

    assert settings.read(old).notify_url == TOPIC
    assert settings.read(old | {"notify_url": CHECK}).notify_url == CHECK
    assert settings.renamed(old) == ["[jobs] notify is deprecated; name it notify_url"]


def test_the_notice_names_the_job_how_it_ended_its_last_line_and_its_runbook(tmp_path):
    failed(tmp_path)
    post = Post()
    held = settings.Settings(monitor={"backup": CHECK}, notify_url=TOPIC)
    text = monitor.notify("backup", table(tmp_path), Monitor(held, post), root=tmp_path)
    assert text == (
        "backup failed with exit code 1; it started 2026-12-02T12:00:00Z."
        " Its last line: no space left Runbook: a backup failed."
    )
    assert post.posted == [(f"{CHECK}/fail", text), (TOPIC, text)]


def test_a_run_of_failures_is_told_once_and_again_after_a_run_that_ended_well(tmp_path):
    post = Post()
    held = Monitor(settings.Settings(notify_url=TOPIC), post)
    jobs = table(tmp_path)
    failed(tmp_path)
    assert monitor.notify("backup", jobs, held, root=tmp_path)
    failed(tmp_path)
    assert monitor.notify("backup", jobs, held, root=tmp_path) == ""
    assert len(post.posted) == 1
    monitor.failing(files.layout(tmp_path), "backup").unlink()
    assert monitor.notify("backup", jobs, held, root=tmp_path)


def test_a_notice_that_arrived_nowhere_is_tried_again_by_the_next_failure(tmp_path):
    jobs = table(tmp_path)
    failed(tmp_path)
    held = settings.Settings(notify_url=TOPIC)
    assert monitor.notify("backup", jobs, Monitor(held, Post(TOPIC)), root=tmp_path)
    post = Post()
    assert monitor.notify("backup", jobs, Monitor(held, post), root=tmp_path)
    assert len(post.posted) == 1


def test_nothing_is_told_of_a_job_whose_last_run_ended_well_or_that_never_ran(tmp_path):
    post = Post()
    held = Monitor(settings.Settings(notify_url=TOPIC), post)
    assert monitor.notify("backup", table(tmp_path), held, root=tmp_path) == ""
    log.record(Run("backup", NOW, NOW + MINUTE, log.OK, 0), root=tmp_path)
    assert monitor.notify("backup", table(tmp_path), held, root=tmp_path) == ""
    assert post.posted == []


def test_a_job_killed_outright_is_told_of_from_the_mark_it_left(tmp_path):
    log.started(files.layout(tmp_path), "backup", NOW)
    post = Post()
    text = monitor.notify(
        "backup",
        table(tmp_path),
        Monitor(settings.Settings(notify_url=TOPIC), post),
        root=tmp_path,
    )
    assert text.startswith(
        "backup was stopped before it ended; it started 2026-12-02T12:00:00Z."
    )


def test_settings_of_the_wrong_kind_are_refused_and_an_unknown_copy_is_named():
    with pytest.raises(settings.BadSettings, match="not text"):
        settings.read({"notify_url": 5})
    with pytest.raises(settings.BadSettings, match="not a path"):
        settings.read({"backup": {"copies": {"first": {"repository_file": "a"}}}})
    held = settings.read(
        {
            "backup": {
                "copies": {"first": {"repository_file": "a", "password_file": "b"}}
            }
        }
    )
    assert held.copy("first").name == "first"
    with pytest.raises(settings.BadSettings, match="the copies are: first"):
        held.copy("second")
