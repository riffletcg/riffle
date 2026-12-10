from datetime import UTC, datetime, timedelta, timezone

import pytest
from hypothesis import given
from hypothesis import strategies as st

from riffle.common import times


def test_now_is_in_utc():
    assert times.now().tzinfo is UTC
    assert times.today() == times.now().date()


def test_a_time_is_written_in_utc_ending_in_z():
    denver = timezone(timedelta(hours=-6))
    assert (
        times.stamp(datetime(2026, 11, 4, 7, 0, 2, tzinfo=denver))
        == "2026-11-04T13:00:02Z"
    )
    assert (
        times.stamp(datetime(2026, 11, 4, 13, 0, 2, 215000, tzinfo=UTC))
        == "2026-11-04T13:00:02.215000Z"
    )


def test_a_written_time_reads_back_as_the_same_instant():
    at = datetime(2026, 11, 4, 13, 0, 2, tzinfo=UTC)
    assert times.parse(times.stamp(at)) == at
    assert times.parse("2026-11-04T15:00:02+02:00") == at


def test_a_time_without_a_zone_is_refused_not_guessed():
    with pytest.raises(ValueError, match="without a zone"):
        times.stamp(datetime(2026, 11, 4))  # noqa: DTZ001
    with pytest.raises(ValueError, match="without a zone"):
        times.parse("2026-11-04T13:00:02")


def test_an_http_date_reads_in_utc():
    assert times.http_date("Wed, 04 Nov 2026 13:00:02 GMT") == datetime(
        2026, 11, 4, 13, 0, 2, tzinfo=UTC
    )


@pytest.mark.parametrize("text", [None, "", "soon", "120", "Wed, 04 Nov 2026 13:00:02"])
def test_what_is_not_an_http_date_reads_as_none(text):
    assert times.http_date(text) is None


# Hypothesis bounds its times naive and gives each a zone itself.
@given(
    st.datetimes(
        datetime(2000, 1, 1),  # noqa: DTZ001
        datetime(2100, 1, 1),  # noqa: DTZ001
        timezones=st.timezones(),
    )
)
def test_a_time_written_and_read_back_is_the_same_instant_in_utc(at):
    read = times.parse(times.stamp(at))

    assert read == at.astimezone(UTC) and read.tzinfo is UTC
