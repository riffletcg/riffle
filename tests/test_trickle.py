"""riffle.trickle: the request log, the pace and the owed list, without a network."""

import json
from datetime import UTC, datetime, timedelta

import pytest

from riffle import net, trickle
from riffle.common import times
from riffle.ingest.mtgo import trickle as mtgo_trickle

NOW = datetime(2026, 9, 21, 12, 0, tzinfo=UTC)


def _req(minutes_ago, verdict="whole"):
    return trickle.Request(
        trickle.stamp(NOW - timedelta(minutes=minutes_ago)),
        "https://x.test",
        200,
        10,
        5,
        verdict,
    )


def test_the_log_reads_back_only_as_far_as_it_needs():
    log = trickle.RequestLog("test")
    for minutes in range(3000, 20, -1):  # about 390 KB: past the first 64 KB read
        log.add(_req(minutes))
    log.add(_req(10, "empty"))
    log.add(_req(1))
    with log.path.open("a") as f:
        f.write("not json\n")
    assert [r.verdict for r in log.since(NOW - timedelta(minutes=15))] == [
        "empty",
        "whole",
    ]
    assert log.count(NOW - timedelta(days=30)) == 2982
    assert trickle.RequestLog("nothing").since(NOW) == []


def test_the_log_reads_lines_stamped_before_and_after_stamps_ended_in_z():
    log = trickle.RequestLog("test")
    earlier = NOW - timedelta(minutes=5)
    log.add(trickle.Request(earlier.isoformat(), "https://x.test", 200, 10, 5, "whole"))
    log.add(_req(0))
    assert [r.at for r in log.since(earlier)] == [
        "2026-09-21T11:55:00+00:00",
        "2026-09-21T12:00:00Z",
    ]
    assert log.count(NOW) == 1


def test_a_stamp_is_the_one_clock_s_utc_to_the_second():
    assert trickle.now is times.now
    assert trickle.stamp(NOW + timedelta(microseconds=5)) == "2026-09-21T12:00:00Z"
    with pytest.raises(ValueError, match="without a zone"):
        trickle.stamp(datetime(2026, 9, 21, 12))  # noqa: DTZ001


def test_the_budget_is_the_level_cut_to_the_ceiling():
    log = trickle.RequestLog("test")
    pace = trickle.Pace(level=3)
    assert pace.budget(log, NOW) == 3
    for minutes in (1, 5, 14, 16):  # the last is outside the window
        log.add(_req(minutes))
    assert pace.budget(log, NOW) == 2
    log.add(_req(0))
    log.add(_req(0))
    assert pace.budget(log, NOW) == 0


def test_throttles_close_together_pause_longer_and_slow_the_pace():
    pace = trickle.Pace(level=3)
    assert pace.throttled(NOW, "429") == NOW + timedelta(hours=3) and (
        pace.level,
        pace.why,
    ) == (2, "429")
    assert pace.paused(NOW + timedelta(hours=2)) == NOW + timedelta(hours=3)
    assert pace.paused(NOW + timedelta(hours=3)) is None
    again = NOW + timedelta(hours=4)
    assert pace.throttled(again, "x") == again + timedelta(hours=6) and pace.level == 1
    third = again + timedelta(hours=7)
    assert (
        pace.throttled(third, "x") == third + timedelta(hours=12) and pace.level == 1
    )  # the slowest level
    assert pace.throttled(third + timedelta(hours=13), "x") == third + timedelta(
        hours=25
    )  # 12 hours at most
    much_later = third + timedelta(days=3)
    assert pace.throttled(much_later, "x") == much_later + timedelta(hours=3)


def test_a_pause_lasts_as_long_as_the_source_asks():
    pace = trickle.Pace(level=2)
    assert pace.throttled(
        NOW, "Retry-After 600", timedelta(minutes=10)
    ) == NOW + timedelta(minutes=10)
    assert (
        pace.throttled(NOW, "Retry-After a date past", timedelta(minutes=-5)) == NOW
    )  # no pause, a page fewer
    assert pace.level == 1


def test_a_run_whose_every_answer_was_whole_adds_a_page_up_to_the_ceiling():
    pace = trickle.Pace()
    assert pace.level == 1  # learned, not assumed: it starts at one
    assert [pace.all_whole() for _ in range(trickle.CEILING)] == [True] * (
        trickle.CEILING - 1
    ) + [False]
    assert pace.level == trickle.CEILING == trickle.LEVELS[-1]


def test_the_pace_survives_a_save_with_its_version():
    pace = trickle.Pace(level=2)
    pace.throttled(NOW, "x")
    trickle.save_pace("test", pace)
    assert trickle.load_pace("test") == pace
    path = trickle.pace_path("test")
    assert json.loads(path.read_text()) == {
        "version": trickle.VERSION,
        "data": vars(pace),
    }
    path.write_text(
        json.dumps({"version": 1, "data": vars(trickle.Pace()) | {"level": 9}})
    )
    assert trickle.load_pace("test").level == trickle.CEILING
    # As saved before the files had a version.
    path.write_text(json.dumps(vars(pace)))
    assert trickle.load_pace("test") == pace
    path.unlink()
    assert trickle.load_pace("test") == trickle.Pace()


def test_a_failed_page_is_due_for_two_runs_then_waits_an_hour_doubling_to_a_day():
    fresh = trickle.Owed(day="2026-09-01", found="x")
    assert (
        fresh.due(NOW) and fresh.retry_at() is None and not fresh.warm()
    )  # never asked for: due now
    waits = []
    at = NOW
    for _ in range(trickle.ROUND * 7):
        fresh.tried(at, "redirect", miss=True)
        waits.append(fresh.retry_at() - at)
        assert fresh.due(at + waits[-1]) and fresh.warm() == (not waits[-1])
        at += waits[-1] + timedelta(minutes=10)  # the next run
    assert [w / timedelta(hours=1) for w in waits[2 :: trickle.ROUND]] == [
        1,
        2,
        4,
        8,
        16,
        24,
        24,
    ]
    assert set(waits) - set(waits[2 :: trickle.ROUND]) == {
        timedelta(0)
    }  # within a round, at once
    assert (fresh.tries, fresh.asks) == (21, 21)


def test_a_page_is_ready_for_an_hour_after_a_try_in_its_round():
    owed = trickle.Owed(day="2026-09-01", found="x")
    assert not owed.ready(NOW)  # never asked
    owed.tried(NOW, "empty", miss=False)
    assert owed.ready(NOW + timedelta(minutes=59)) and not owed.ready(
        NOW + timedelta(hours=1)
    )
    owed.tried(NOW, "empty", miss=False)
    owed.tried(NOW, "empty", miss=False)
    assert not owed.ready(NOW) and owed.rounds == 1  # its round over


def test_an_old_page_waits_a_week_after_each_round():
    old = trickle.Owed(day="2026-08-01", found="x")
    old.tried(NOW, "not published yet", miss=False)
    assert (old.tries, old.asks, old.last) == (
        0,
        1,
        "not published yet",
    )  # asked, not a miss
    assert old.due(NOW) and old.warm()
    old.tried(NOW, "empty", miss=False)
    old.tried(NOW, "empty", miss=False)
    assert not old.due(NOW + timedelta(days=6)) and old.due(NOW + timedelta(days=7))


def test_the_owed_list_survives_a_save_with_its_version():
    owed = {"a": trickle.Owed(day="2026-09-01", found="x", tries=2)}
    trickle.save_owed("test", owed)
    assert trickle.load_owed("test") == owed
    path = trickle.owed_path("test")
    assert json.loads(path.read_text()) == {
        "version": trickle.VERSION,
        "data": {"a": vars(owed["a"])},
    }
    # As saved before the files had a version.
    path.write_text(json.dumps({"a": vars(owed["a"])}))
    assert trickle.load_owed("test") == owed
    path.unlink()
    assert trickle.load_owed("test") == {}


FULL_PACE, FULL_OWED = (
    vars(trickle.Pace()),
    vars(trickle.Owed(day="2026-09-01", found="x")),
)
DAMAGED = {
    "cut off": '{"version": 1, "data": {"paused_until": "2026-09-21T15:00:00Z"',
    "not an object": "[]",
    "null": "null",
    "an unknown version": json.dumps({"version": 99, "data": {}}),
    "a version with no data": json.dumps({"version": 1}),
}
NOT_A_PACE = {
    "an unknown field": FULL_PACE | {"whole_streak": 13},
    "a field missing": {k: v for k, v in FULL_PACE.items() if k != "why"},
    "a field of the wrong type": FULL_PACE | {"level": [1]},
}
NOT_OWED = {
    "an unknown field": {"a": FULL_OWED | {"oops": 1}},
    "a field missing": {"a": {"day": "2026-09-01", "found": "x"}},
    "a field of the wrong type": {"a": FULL_OWED | {"rounds": None}},
    "an entry that is not a table": {"a": 1},
}
CASES = [
    *[("pace", text) for text in DAMAGED.values()],
    *[("owed", text) for text in DAMAGED.values()],
    *[
        ("pace", json.dumps({"version": 1, "data": data}))
        for data in NOT_A_PACE.values()
    ],
    *[("owed", json.dumps({"version": 1, "data": data})) for data in NOT_OWED.values()],
    ("owed", json.dumps(NOT_OWED["a field missing"])),
]
IDS = [
    *[f"pace {name}" for name in DAMAGED],
    *[f"owed {name}" for name in DAMAGED],
    *[f"pace with {name}" for name in NOT_A_PACE],
    *[f"owed with {name}" for name in NOT_OWED],
    "owed from before versions with a field missing",
]


@pytest.fixture
def frozen(monkeypatch):
    """The one clock stopped at NOW."""
    monkeypatch.setattr(times, "now", lambda: NOW)


@pytest.mark.parametrize(("kind", "text"), CASES, ids=IDS)
def test_a_state_file_that_is_not_what_was_saved_is_set_aside_logged_and_started_fresh(
    kind, text, frozen, caplog
):
    path = trickle.pace_path("test") if kind == "pace" else trickle.owed_path("test")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    loaded = trickle.load_pace("test") if kind == "pace" else trickle.load_owed("test")
    assert loaded == (trickle.Pace() if kind == "pace" else {})
    aside = path.with_name(f"{path.name}.damaged-20260921T120000Z")
    assert not path.exists() and aside.read_text() == text
    (record,) = caplog.records
    assert (
        record.levelname == "ERROR"
        and str(path) in record.getMessage()
        and aside.name in record.getMessage()
    )


def test_a_second_damaged_file_in_the_same_second_is_set_aside_beside_the_first(frozen):
    path = trickle.owed_path("test")
    path.parent.mkdir(parents=True, exist_ok=True)
    for text in ("[1]", "[2]"):
        path.write_text(text)
        assert trickle.load_owed("test") == {}
    first = path.with_name(f"{path.name}.damaged-20260921T120000Z")
    assert (
        first.read_text() == "[1]"
        and first.with_name(f"{first.name}-1").read_text() == "[2]"
    )


@pytest.mark.parametrize("kind", ["owed", "pace"])
def test_a_run_that_finds_its_state_damaged_keeps_collecting_and_keeps_the_damaged_file(
    kind, frozen
):
    path = (
        trickle.pace_path(mtgo_trickle.SOURCE)
        if kind == "pace"
        else trickle.owed_path(mtgo_trickle.SOURCE)
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(DAMAGED["cut off"])
    asked = []

    def get(url):
        asked.append(url)
        return net.Answer(404, url, b"")

    mtgo_trickle.run_trickle(get=get, clock=lambda: NOW, sleep=lambda seconds: None)
    assert asked[-1] == "https://www.mtgo.com/decklists/2026/09"
    assert (
        path.with_name(f"{path.name}.damaged-20260921T120000Z").read_text()
        == DAMAGED["cut off"]
    )
    assert json.loads(path.read_text())["version"] == trickle.VERSION


def test_an_owed_item_set_aside_is_one_line_appended_and_synced(monkeypatch):
    synced = []
    monkeypatch.setattr("os.fsync", synced.append)
    entry = trickle.Owed(day="2026-09-31", found="x")
    trickle.set_aside("test", "odd", entry, "its name holds no real date", NOW)
    (line,) = trickle.set_aside_path("test").read_text().splitlines()
    assert json.loads(line) == {
        "key": "odd",
        "why": "its name holds no real date",
        "at": "2026-09-21T12:00:00Z",
    } | vars(entry)
    assert synced
