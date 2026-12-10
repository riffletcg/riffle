"""The heartbeat and the nightly reading of the second capture's bucket.

It also covers what telemetry carries.
"""

import json
import shutil
from datetime import timedelta
from pathlib import Path

import pytest
from opentelemetry import trace
from opentelemetry.sdk.trace.export.in_memory_span_exporter import InMemorySpanExporter

from riffle.captures.second import Cover
from riffle.common import files
from riffle.jobs import heartbeat, running, second, telemetry
from riffle.jobs.settings import BadSettings, Settings
from riffle.jobs.tools import Done, Failed
from riffle.sources.http import user_agent
from tests.providers.support import defined
from tests.unit.captures import test_reconcile
from tests.unit.captures.support import TARGETS
from tests.unit.jobs.support import MINUTE, NOW, Clock, Tools, daily, table

DAY = timedelta(days=1)
HOUR = timedelta(hours=1)
SOURCES = {"cardkingdom": defined("cardkingdom")}
COVERED = {
    "cardkingdom": [Cover("pricelist")],
    "scryfall": [Cover("*")],
    "goatbots": [],
}
KINGDOM = TARGETS["cardkingdom"]


def test_the_heartbeat_says_who_asks_and_how_each_covered_feed_stands(tmp_path):
    daily(tmp_path, 3)
    held = heartbeat.compose(SOURCES, COVERED, table(tmp_path), root=tmp_path, now=NOW)
    assert (held["version"], held["written"], held["user_agent"]) == (
        1,
        "2026-12-02T12:00:00Z",
        user_agent(),
    )
    [feed] = held["feeds"]
    assert (feed["source"], feed["feed"], feed["checked"]) == (
        "cardkingdom",
        "pricelist",
        "2026-12-02T11:59:00Z",
    )
    assert (feed["due_by"], feed["every_seconds"]) == ("2026-12-02T23:59:00Z", 43200)


def test_a_beat_writes_the_heartbeat_and_copies_it_to_its_remote_by_the_file_of_remotes(
    tmp_path,
):
    daily(tmp_path, 3)
    held = Settings(
        heartbeat_remote="r2:second/heartbeat/heartbeat.json",
        rclone_config=tmp_path / "rclone.conf",
    )
    run = Tools()
    done = heartbeat.beat(
        SOURCES, COVERED, table(tmp_path), held, root=tmp_path, now=NOW, runner=run
    )
    assert (done.feeds, done.uploaded, done.path) == (
        1,
        True,
        tmp_path / "jobs" / "heartbeat.json",
    )
    assert json.loads(done.path.read_text())["feeds"][0]["feed"] == "pricelist"
    assert run.calls == [
        [
            "rclone",
            "--config",
            str(tmp_path / "rclone.conf"),
            "copyto",
            str(done.path),
            "r2:second/heartbeat/heartbeat.json",
        ]
    ]


def test_with_no_remote_nothing_is_copied_and_a_copy_that_fails_fails_the_beat(
    tmp_path,
):
    run = Tools()
    done = heartbeat.beat(
        SOURCES,
        COVERED,
        table(tmp_path),
        Settings(),
        root=tmp_path,
        now=NOW,
        runner=run,
    )
    assert (done.uploaded, run.calls, done.alive, done.age) == (False, [], False, None)
    refuses = Tools((["copyto"], Done(1, err="403 Forbidden\n")))
    with pytest.raises(
        Failed, match="rclone copyto failed with exit code 1: 403 Forbidden"
    ):
        heartbeat.beat(
            SOURCES,
            COVERED,
            table(tmp_path),
            Settings(heartbeat_remote="r2:x"),
            root=tmp_path,
            runner=refuses,
        )


def test_collectors_count_as_asking_while_their_newest_attempt_is_in_timer_and_limit(
    tmp_path,
):
    daily(tmp_path, 3, until=NOW - 14 * MINUTE)
    jobs = table(tmp_path)
    # Nothing is learned from two gaps, so the collector's five minutes and ten-minute
    # limit stand in.
    young = heartbeat.beat(SOURCES, COVERED, jobs, Settings(), root=tmp_path, now=NOW)
    assert (young.alive, young.age, young.allowed) == (True, 14 * MINUTE, 15 * MINUTE)
    old = heartbeat.beat(
        SOURCES, COVERED, jobs, Settings(), root=tmp_path, now=NOW + 2 * MINUTE
    )
    assert (old.alive, old.age) == (False, 16 * MINUTE)


def test_once_a_feed_taught_its_cadence_the_shortest_usual_gap_and_its_margin_decide(
    tmp_path,
):
    daily(tmp_path, 16)
    jobs = table(tmp_path)
    assert heartbeat.allowed(files.layout(tmp_path), jobs, NOW) == 1.25 * DAY
    late = heartbeat.beat(
        SOURCES, COVERED, jobs, Settings(), root=tmp_path, now=NOW + 1.25 * DAY + HOUR
    )
    assert not late.alive


def test_the_nightly_reading_copies_what_is_unhandled_reads_it_in_and_writes_it_down(
    tmp_path,
):
    data = tmp_path / "data"
    test_reconcile.history(data)

    def copy(command, cwd):
        test_reconcile.put(Path(command[-1]), test_reconcile.listing("9.99"))
        test_reconcile.miss(Path(command[-1]), slot=NOW - 36 * HOUR)
        return Done(0)

    run = Tools((["rclone", "copy"], copy))
    held = Settings(
        second_capture_remote="r2:second/", rclone_config=tmp_path / "rclone.conf"
    )
    done = second.reconcile(
        test_reconcile.SOURCES, held, root=data, now=NOW, runner=run
    )
    assert (len(done.imported), len(done.lost)) == (1, 1)
    rules = data / "jobs" / "reconcile.filter"
    assert run.calls == [
        [
            *("rclone", "--config", str(tmp_path / "rclone.conf")),
            *("copy", "--filter-from", str(rules), "r2:second", str(data / "second")),
        ]
    ]
    assert rules.read_text() == "+ /captures/**\n+ /misses/**\n- **\n"
    said = second.last(files.layout(data))
    assert (said["at"], said["read"], said["imported"]) == (
        "2026-12-02T12:00:00Z",
        2,
        1,
    )
    assert said["lost"] == ["cardkingdom pricelist from 2026-12-01T00:00:00Z"]


@pytest.mark.skipif(shutil.which("rclone") is None, reason="rclone is not installed")
def test_with_rclone_itself_the_bucket_is_untouched_and_nothing_handled_is_copied_again(
    tmp_path,
):
    data, bucket = tmp_path / "data", tmp_path / "remote"
    test_reconcile.history(data)
    test_reconcile.put(bucket, test_reconcile.listing("9.99"))
    test_reconcile.miss(bucket, slot=NOW - 36 * HOUR)
    (bucket / "heartbeat.json").write_text("{}")
    before = sorted(path.relative_to(bucket) for path in bucket.rglob("*"))
    held = Settings(second_capture_remote=str(bucket))
    done = second.reconcile(test_reconcile.SOURCES, held, root=data, now=NOW)
    assert (len(done.imported), len(done.lost)) == (1, 1)
    assert sorted(path.relative_to(bucket) for path in bucket.rglob("*")) == before
    mirror = data / "second"
    assert not (mirror / "heartbeat.json").exists()
    # The body is in the store, so here only its name is kept.
    assert (mirror / "reconciled" / test_reconcile.TRY / "body").read_bytes() == b""
    again = second.reconcile(test_reconcile.SOURCES, held, root=data, now=NOW)
    assert (data / "jobs" / "reconcile.filter").read_text().splitlines()[:2] == [
        f"- /{test_reconcile.TRY}/body",
        f"- /{test_reconcile.TRY}/exchange.json",
    ]
    assert (
        again.read,
        list(mirror.glob("captures/*/*/*/*")),
        list(mirror.glob("misses/*/*/*")),
    ) == (
        0,
        [],
        [],
    )
    test_reconcile.put(
        bucket, test_reconcile.listing("7.77"), slot=test_reconcile.SLOT + 12 * HOUR
    )
    third = second.reconcile(test_reconcile.SOURCES, held, root=data, now=NOW + DAY)
    assert (third.read, third.imported) == (
        1,
        ["cardkingdom pricelist from 2026-12-02T12:00:00Z"],
    )
    assert len(test_reconcile.kept(tmp_path)) == 2


def test_a_reading_from_a_folder_asks_no_remote_and_one_with_neither_is_refused(
    tmp_path,
):
    data = tmp_path / "data"
    test_reconcile.history(data)
    test_reconcile.put(tmp_path / "bucket", test_reconcile.listing("9.99"))
    run = Tools()
    done = second.reconcile(
        test_reconcile.SOURCES,
        Settings(),
        root=data,
        folder=tmp_path / "bucket",
        now=NOW,
        runner=run,
    )
    assert (len(done.imported), run.calls) == (1, [])
    assert (tmp_path / "bucket" / "reconciled" / done.moved[0]).exists()
    with pytest.raises(BadSettings, match="no remote for the second capture's bucket"):
        second.reconcile(test_reconcile.SOURCES, Settings(), root=data, runner=run)
    assert second.last(files.layout(tmp_path / "none")) is None


def test_a_runs_span_carries_the_job_and_how_it_ended_and_no_secret(tmp_path):
    exporter = InMemorySpanExporter()
    trace.set_tracer_provider(telemetry.provider(exporter))
    check = "https://monitor.example/ping/a-secret-check"
    held = Settings(
        monitor={"collect-one": check}, notify_url="https://push.example/a-secret-topic"
    )

    def send(address, body):
        raise OSError(f"{address} did not answer")

    code = running.run(
        "collect-one",
        table=table(tmp_path),
        root=tmp_path,
        settings=held,
        clock=Clock(),
        execute=lambda command, timeout, out: (
            1,
            "a line that names https://push.example/a-secret-topic",
        ),
        send=send,
    )
    assert code == 1
    [span] = [span for span in exporter.get_finished_spans() if span.name == "run"]
    assert dict(span.attributes) == {
        "job": "collect-one",
        "outcome": "failed",
        "code": 1,
    }
    assert span.instrumentation_scope.name == "riffle.jobs"
    assert span.resource.attributes["service.name"] == "riffle"
    assert "secret" not in span.to_json()


def test_with_no_collector_named_spans_are_sent_nowhere(monkeypatch):
    for name in telemetry.NAMED:
        monkeypatch.delenv(name, raising=False)
    assert telemetry.provider()._active_span_processor._span_processors == ()
    monkeypatch.setenv("OTEL_EXPORTER_OTLP_ENDPOINT", "http://localhost:4318")
    made = telemetry.provider()
    assert len(made._active_span_processor._span_processors) == 1
    made.shutdown()
