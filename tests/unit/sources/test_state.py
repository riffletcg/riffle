import json
from datetime import UTC, date, datetime, timedelta

import pytest

from riffle.common import hashing
from riffle.common.errors import Unreadable
from riffle.sources import state as states
from riffle.sources.contract import Fetched, Outcome, Request, Stamp
from riffle.sources.http import Sent
from riffle.sources.pace import Limits
from riffle.sources.queue import Owed
from riffle.sources.state import State, Validator

NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)
LIMITS = Limits(requests=5, window=timedelta(minutes=15), daily=100)


def fetched(
    outcome, body=b"", headers=(), not_before=None, detail="", status="HTTP/1.1 200 OK"
):
    request = Request("GET", "https://example.test/feed", ())
    return Fetched(
        request,
        status,
        tuple(headers),
        body,
        Stamp(NOW, "fetched"),
        outcome,
        not_before,
        detail,
    )


def through_disk(state: State) -> State:
    files = {
        name: json.loads(json.dumps(content))
        for name, content in states.dump(state).items()
    }
    return states.load(files, state.digests)


def test_a_not_before_time_is_still_in_force_after_the_state_is_written_and_read_back():
    state = State()
    until = NOW + timedelta(hours=2)
    state.record(
        "feed",
        fetched(Outcome.THROTTLED, not_before=until, status="HTTP/1.1 429 Too Many"),
        [],
        LIMITS,
        NOW,
    )

    again = through_disk(state)

    assert again.not_before == {"feed": until}
    assert again.pace.paused_until == until
    assert "429" in again.pace.why


def test_every_part_of_the_state_survives_being_written_and_read_back():
    state = State(digests={"feed": "ab" * 32})
    state.owed["event-2026-12-0112345"] = Owed(day=date(2026, 12, 1), found=NOW)
    state.owed["event-2026-12-0112345"].tried(NOW, "partial")
    state.sweep["months"] = {"2026-12": {"read": "2026-12-02T12:00:00Z", "events": 4}}
    state.record(
        "feed",
        fetched(Outcome.EMPTY, detail="no rows"),
        [Sent(NOW, "u", 200)],
        LIMITS,
        NOW,
        "prices",
    )
    state.record(
        "other",
        fetched(Outcome.LIST, b"x", [("ETag", '"v1"')]),
        [Sent(NOW, "u", 200)],
        LIMITS,
        NOW,
    )

    assert through_disk(state) == state


def test_the_state_is_written_as_the_seven_named_files_each_with_its_version():
    files = states.dump(State())

    assert tuple(files) == states.FILES
    assert all(content["version"] == states.VERSION for content in files.values())


def test_a_state_file_of_another_version_is_an_error_and_not_an_empty_state():
    files = states.dump(State())
    files["owed.json"]["version"] = 99

    with pytest.raises(Unreadable, match="version 99"):
        states.load(files)


@pytest.mark.parametrize(
    "damaged", [[], {"version": 1}, {"version": 1, "data": {"x": {"day": "never"}}}]
)
def test_a_state_file_that_does_not_hold_what_it_should_is_an_error(damaged):
    with pytest.raises(Unreadable):
        states.load({"owed.json": damaged})


def test_a_source_with_no_state_files_yet_starts_empty():
    assert states.load({}) == State()


def test_every_request_sent_counts_against_the_window_and_the_days_budget():
    state = State()
    sent = [Sent(NOW, "u", 500), Sent(NOW + timedelta(seconds=1), "u", 200)]

    state.record("feed", fetched(Outcome.LIST, b"x"), sent, LIMITS, NOW, "prices")

    assert state.pace.in_window(NOW + timedelta(seconds=2), LIMITS) == 2
    assert state.budget.days[NOW.date()] == {"prices": 2}


def test_only_a_kept_body_gives_the_feed_its_digest_and_etag():
    state = State()
    state.record(
        "feed", fetched(Outcome.LIST, b"whole", [("etag", '"v1"')]), [], LIMITS, NOW
    )
    state.record(
        "feed", fetched(Outcome.PARTIAL, b"cut", [("ETag", '"v2"')]), [], LIMITS, NOW
    )
    state.record(
        "feed", fetched(Outcome.NOT_MODIFIED, None, [("ETag", '"v3"')]), [], LIMITS, NOW
    )

    assert state.etags == {"feed": Validator('"v1"', hashing.sha256(b"whole"))}
    assert state.digests == {"feed": hashing.sha256(b"whole")}


def test_an_etag_is_sent_only_while_the_body_it_came_with_is_the_feeds_last_capture():
    state = State()
    state.record(
        "feed", fetched(Outcome.LIST, b"whole", [("ETag", '"v1"')]), [], LIMITS, NOW
    )
    assert state.etag("feed") == '"v1"'

    another_writer_kept_since = states.load(
        states.dump(state), {"feed": hashing.sha256(b"newer")}
    )
    nothing_kept = states.load(states.dump(state))

    assert another_writer_kept_since.etag("feed") is None
    assert nothing_kept.etag("feed") is None


def test_an_etag_kept_without_the_digest_of_its_body_is_dropped_when_read():
    held = {"etags.json": {"version": states.VERSION, "data": {"feed": '"v1"'}}}

    assert states.load(held, {"feed": hashing.sha256(b"whole")}).etags == {}


def test_empty_answers_count_until_a_person_should_look_and_a_kept_one_ends_the_run():
    state = State()
    for day in range(states.WARN_AFTER):
        assert not state.empties.get("feed", states.Empties("", NOW, NOW, 0)).warns
        state.record(
            "feed",
            fetched(Outcome.EMPTY, detail="no rows"),
            [],
            LIMITS,
            NOW + timedelta(days=day),
        )

    assert state.empties["feed"].runs == states.WARN_AFTER
    assert state.empties["feed"].warns
    assert state.empties["feed"].first == NOW
    state.record("feed", fetched(Outcome.LIST, b"rows"), [], LIMITS, NOW)
    assert state.empties == {}


def test_a_failure_to_answer_backs_the_source_off_and_an_answer_clears_the_feeds_wait():
    state = State()
    state.not_before["feed"] = NOW
    state.record(
        "feed",
        fetched(Outcome.TRANSPORT, None, detail="timed out", status=None),
        [],
        LIMITS,
        NOW,
    )
    assert state.pace.paused_until == NOW + LIMITS.backoff
    assert state.pace.why == "timed out"

    state.record("feed", fetched(Outcome.UNCHANGED, b"x"), [], LIMITS, NOW)
    assert state.pace.failures == 0
    assert "feed" not in state.not_before
