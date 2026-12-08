from datetime import UTC, datetime, timedelta

import pytest

from riffle.sources.pace import Budget, Limits, Pace, allow, not_before

NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)
MINUTE = timedelta(minutes=1)
LIMITS = Limits(
    requests=5,
    window=15 * MINUTE,
    gap=timedelta(seconds=5),
    pauses=(timedelta(hours=3), timedelta(hours=6), timedelta(hours=12)),
    levels=5,
)


def ask(limits=LIMITS, pace=None, budget=None, waits=None, now=NOW, **more):
    return allow(
        limits, pace or Pace(), budget or Budget(), waits or {}, "feed", now, **more
    )


def test_a_source_that_was_never_asked_may_be_asked():
    assert ask().ok


def test_retry_after_in_seconds_is_a_time_that_long_from_now():
    assert not_before("120", NOW) == NOW + timedelta(seconds=120)


def test_retry_after_as_an_http_date_is_that_time():
    assert not_before("Wed, 02 Dec 2026 15:00:00 GMT", NOW) == NOW + timedelta(hours=3)


@pytest.mark.parametrize(
    "header", [None, "", "soon", "-5", "0", "Wed, 02 Dec 2026 09:00:00 GMT", "9" * 400]
)
def test_a_retry_after_that_names_no_wait_gives_no_time(header):
    assert not_before(header, NOW) is None


def test_a_throttle_pauses_as_long_as_the_source_asked():
    pace = Pace()
    until = pace.throttled(NOW, LIMITS, "HTTP 429", NOW + timedelta(hours=1))

    verdict = ask(pace=pace, now=NOW + timedelta(minutes=59))

    assert until == NOW + timedelta(hours=1)
    assert not verdict.ok
    assert verdict.until == until
    assert "HTTP 429" in verdict.why
    assert ask(pace=pace, now=until).ok


def test_a_throttle_without_a_named_wait_pauses_longer_each_time_it_comes_again_soon():
    pace = Pace()
    first = pace.throttled(NOW, LIMITS, "HTTP 403", None)
    second = pace.throttled(first, LIMITS, "HTTP 403", None)
    third = pace.throttled(second, LIMITS, "HTTP 403", None)
    fourth = pace.throttled(third, LIMITS, "HTTP 403", None)
    later = pace.throttled(fourth + timedelta(days=2), LIMITS, "HTTP 403", None)

    assert first - NOW == timedelta(hours=3)
    assert second - first == timedelta(hours=6)
    assert third - second == timedelta(hours=12)
    assert fourth - third == timedelta(hours=12), (
        "the longest pause is the last one listed"
    )
    assert later - (fourth + timedelta(days=2)) == timedelta(hours=3), (
        "a throttle long after starts over"
    )


def test_a_feeds_own_not_before_time_holds_that_feed_only():
    waits = {"feed": NOW + MINUTE}

    assert not ask(waits=waits).ok
    assert allow(LIMITS, Pace(), Budget(), waits, "another", NOW).ok


def test_failures_back_off_doubling_up_to_the_cap_and_an_answer_starts_over():
    pace = Pace()
    waits = [pace.failed(NOW, LIMITS, "no answer") - NOW for _v in range(12)]

    assert waits[:3] == [5 * MINUTE, 10 * MINUTE, 20 * MINUTE]
    assert waits[-1] == timedelta(days=1)
    pace.answered()
    assert pace.failed(NOW, LIMITS, "no answer") - NOW == 5 * MINUTE


def test_the_window_holds_only_as_many_requests_as_the_limits_allow():
    pace = Pace()
    for i in range(5):
        pace.sent(NOW + i * MINUTE, LIMITS)

    full = ask(pace=pace, now=NOW + 5 * MINUTE)

    assert not full.ok
    assert full.until == NOW + 15 * MINUTE, (
        "room opens when the oldest request leaves the window"
    )
    assert ask(pace=pace, now=NOW + 15 * MINUTE).ok


def test_two_requests_are_never_closer_than_the_gap():
    pace = Pace()
    pace.sent(NOW, LIMITS)

    assert not ask(pace=pace, now=NOW + timedelta(seconds=4)).ok
    assert ask(pace=pace, now=NOW + timedelta(seconds=5)).ok


def test_a_days_budget_is_counted_by_utc_day_and_every_request_counts():
    limits = Limits(requests=1000, window=MINUTE, daily=3, order=("prices", "products"))
    budget = Budget()
    late = datetime(2026, 12, 2, 23, 59, tzinfo=UTC)
    for _v in range(3):
        budget.count(late, "prices")

    spent = ask(limits=limits, budget=budget, now=late, kind="prices")

    assert not spent.ok
    assert spent.until == datetime(2026, 12, 3, tzinfo=UTC)
    assert ask(limits=limits, budget=budget, now=spent.until, kind="prices").ok


def test_what_is_left_of_a_budget_is_kept_for_the_kind_that_comes_first():
    limits = Limits(
        requests=1000, window=MINUTE, daily=10, order=("prices", "products")
    )
    budget = Budget()
    for _v in range(6):
        budget.count(NOW, "prices")

    assert ask(limits=limits, budget=budget, kind="prices", ahead=4).ok
    assert not ask(limits=limits, budget=budget, kind="products", ahead=4).ok
    assert ask(limits=limits, budget=budget, kind="products", ahead=3).ok


def test_a_queue_sources_level_falls_on_a_throttle_and_rises_after_a_whole_run():
    pace = Pace(level=3)

    pace.throttled(NOW, LIMITS, "HTTP 429", None)
    assert pace.level == 2
    pace.run_ended(False, LIMITS)
    assert pace.level == 2
    for _v in range(9):
        pace.run_ended(True, LIMITS)
    assert pace.level == 5, "never past the most the limits allow"
    assert pace.room(NOW, LIMITS) == 5
    pace.sent(NOW, LIMITS)
    pace.sent(NOW, LIMITS)
    assert pace.room(NOW, LIMITS) == 3, "and never past what the window has left"


def test_only_the_gap_and_the_window_are_waits_a_run_sits_out():
    soon = Pace(recent=[NOW])
    full = Pace(recent=[NOW - MINUTE] * LIMITS.requests)
    paused = Pace(paused_until=NOW + MINUTE)
    spent = Budget({NOW.date(): {"other": 9}})

    assert ask(pace=soon).spacing
    assert ask(pace=full).spacing
    assert not ask(pace=paused).spacing
    assert not ask(waits={"feed": NOW + MINUTE}).spacing
    assert not ask(Limits(requests=5, window=MINUTE, daily=9), budget=spent).spacing
