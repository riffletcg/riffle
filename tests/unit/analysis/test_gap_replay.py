"""Gap replay: a far-only schedule trusted from g gaps.

It is replayed on each feed's publish times.
"""

import json
import random
from datetime import UTC, datetime, timedelta

from riffle.analysis import gap_replay, run_record, running
from riffle.common import times
from riffle.sources import cadence
from tests.unit.analysis.making import table

START = datetime(2026, 10, 1, tzinfo=UTC)
EVERY = timedelta(minutes=5)
DAY = timedelta(days=1)


def test_the_far_rule_copied_here_agrees_with_the_collector_s_on_random_histories():
    rng = random.Random(7)
    for _v in range(400):
        mean = rng.choice([timedelta(minutes=5), timedelta(hours=1), DAY])
        made = [START]
        for _gap in range(rng.randint(0, 40)):
            made.append(made[-1] + mean * rng.expovariate(1.0))
        made = made[: rng.randint(0, len(made))]
        now = (made[-1] if made else START) + DAY * rng.random() * 2
        rate = rng.choice([0.0, 0.01, 0.2])
        checks = [
            (now - DAY * rng.random() * 10, rng.random() < rate)
            for _check in range(rng.randint(0, 300))
        ]
        every = rng.choice([timedelta(minutes=1), EVERY])
        busy = timedelta(minutes=rng.random() * 20)
        assert gap_replay.far(made, checks, now, every, busy) == cadence.far(
            made, checks, now, every, busy
        )


def test_a_publish_shorter_than_the_far_interval_trusted_after_g_gaps_is_missed():
    daily = [START + DAY * n for n in range(4)]
    short = [daily[-1] + timedelta(minutes=10), daily[-1] + timedelta(minutes=40)]
    made = daily + short + [short[-1] + DAY * n for n in range(1, 4)]
    # Three gaps of a day give a far interval of an hour, so the publish that lives 30
    # minutes between two far checks is gone; asked at every firing, it is caught.
    trusted = gap_replay.replay(made, 3, EVERY, START)
    assert trusted.missed == ((short[0], timedelta(minutes=30)),)
    assert gap_replay.replay(made, 30, EVERY, START).missed == ()
    assert trusted.checks < gap_replay.replay(made, 30, EVERY, START).checks


def test_a_gap_is_a_record_low_when_it_is_shorter_than_every_gap_before_it():
    falling = [START + timedelta(hours=hours) for hours in (0, 5, 9, 12)]
    rising = [START + timedelta(hours=hours) for hours in (0, 3, 7, 12)]
    assert gap_replay.records([falling, rising, falling[:3]], 2) == (1, 2)


def write_build(root, build_id, inputs):
    folder = root / "builds" / build_id
    folder.mkdir(parents=True)
    (folder / "manifest.json").write_text(
        json.dumps({"schema_version": 1, "inputs": inputs}), encoding="utf-8"
    )


def test_the_run_reads_publish_times_from_the_build_manifests_and_replays_each_g(
    tmp_path,
):
    root = tmp_path / "data"
    rng = random.Random(3)
    for build in range(2):
        inputs = []
        for feed, every in (("daily", DAY), ("hourly", timedelta(hours=6))):
            at = START + every * 20 * build
            for _v in range(20):
                at += every * (0.5 + rng.random())
                inputs.append(
                    {
                        "source": "store",
                        "feed": feed,
                        "stamp": times.stamp(at),
                        "sha256": "0" * 64,
                    }
                )
        write_build(root, f"2026120{build + 1}T000000Z-0000000", inputs)
    parameters = {"least": "2", "most": "4", "phases": "2"}
    done = running.perform(
        "gap-replay", root=root, parameters=parameters, seed=7, out=tmp_path / "out"
    )
    assert run_record.verify(done.folder, done.run_id) == []
    assert [row["g"] for row in table(done, "by-g")] == ["2", "3", "4"]
    assert {row["feed"] for row in table(done, "feeds")} == {
        "store/daily",
        "store/hourly",
    }
    records = table(done, "records")
    assert [row["n"] for row in records] == ["2", "2", "2"] and records[0][
        "bound"
    ] == "0.333333"
    assert (done.folder / "charts" / "missed.svg").is_file() and (
        done.folder / "charts" / "records.svg"
    ).is_file()
