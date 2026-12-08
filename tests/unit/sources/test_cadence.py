from datetime import UTC, datetime, timedelta

from riffle.sources import cadence, lateness

DAY = timedelta(days=1)
HOUR = timedelta(hours=1)
EVERY = timedelta(minutes=5)
START = datetime(2026, 10, 1, 9, tzinfo=UTC)


def daily(count: int, start: datetime = START) -> list[datetime]:
    return [start + i * DAY for i in range(count)]


def test_the_exact_upper_bound_on_a_failure_rate_matches_the_known_value():
    assert round(cadence.upper(0, 90), 4) == 0.0327
    assert cadence.upper(5, 5) == 1.0


def test_a_feed_with_few_publishes_is_asked_at_every_firing():
    made = daily(5)
    now = made[-1] + HOUR

    plan = cadence.next_due(made, [(now - EVERY, False)], now, EVERY)

    assert plan.learning
    assert plan.ask
    assert plan.expected is None


def test_a_learned_feed_waits_for_its_far_check_between_publishes():
    made = daily(30)
    now = made[-1] + 2 * HOUR
    checks = [(now - timedelta(minutes=10) - i * EVERY, False) for i in range(500)][
        ::-1
    ]

    plan = cadence.next_due(made, checks, now, EVERY)

    assert not plan.learning
    assert plan.expected == made[-1] + DAY
    assert not plan.ask
    assert plan.far == cadence.LONGEST, (
        "a clean record and a daily feed need few checks"
    )
    assert plan.next == checks[-1][0] + plan.far
    assert plan.due == plan.next, "a feed not yet due is next asked when it becomes due"


def test_asking_goes_on_at_every_firing_once_the_expected_time_has_come():
    made = daily(30)
    now = made[-1] + DAY + timedelta(minutes=1)

    plan = cadence.next_due(made, [(now - timedelta(minutes=1), False)], now, EVERY)

    assert plan.ask
    assert plan.opens <= now


def test_the_far_interval_is_never_under_the_firing_interval_nor_over_an_hour():
    hourly = [START + i * HOUR for i in range(40)]
    now = hourly[-1] + EVERY
    failing = [(now - i * EVERY, True) for i in range(50)]

    assert cadence.far(hourly, failing, now, EVERY) == EVERY
    assert (
        cadence.far(daily(40), [(START, False)] * 500, daily(40)[-1], EVERY)
        <= cadence.LONGEST
    )


def test_a_feed_that_goes_online_after_it_is_made_gets_a_lead_below_zero():
    made = daily(40)
    online = {at: at + 2 * HOUR for at in made}

    assert cadence.lead(made, made[-1], online) == -2 * HOUR
    assert cadence.lead(made, made[-1]) == timedelta(0)


def test_a_feed_is_not_judged_late_until_it_has_enough_gaps():
    assert lateness.is_late(daily(10), START + 60 * DAY) is None


def test_a_daily_feed_is_late_once_it_is_silent_past_its_longest_gap_and_margin():
    made = daily(30)

    on_time = lateness.is_late(made, made[-1] + DAY + HOUR)
    late = lateness.is_late(made, made[-1] + 2 * DAY)

    assert on_time.usual == DAY
    assert on_time.margin == lateness.MARGIN
    assert not on_time.late
    assert late.late


def test_a_feed_that_skips_weekends_is_not_late_on_a_weekend():
    made = [at for at in daily(60) if at.weekday() < 5]
    friday = made[-1]
    assert friday.weekday() == 4

    verdict = lateness.is_late(made, friday + 3 * DAY)

    assert verdict.longest == 3 * DAY
    assert not verdict.late
    assert lateness.is_late(made, friday + 4 * DAY).late


def test_the_margin_grows_to_allow_the_alarms_a_feeds_own_record_would_have_raised():
    made = daily(30)
    made.append(made[-1] + 2 * DAY)
    made += [made[-1] + (i + 1) * DAY for i in range(5)]
    made.append(made[-1] + 3 * DAY)

    assert lateness.margin(daily(30), made[-1]) == lateness.MARGIN
    assert lateness.margin(made, made[-1]) == 1.5, (
        "the second largest overrun: one alarm a year is allowed"
    )
