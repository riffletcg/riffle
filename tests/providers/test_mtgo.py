from datetime import UTC, date, datetime, timedelta

import pytest

from riffle.common import times
from riffle.sources import Item, Outcome, mtgo
from riffle.sources import state as states
from riffle.sources.queue import Owed
from riffle.sources.state import State
from tests.providers import support
from tests.providers.support import NOW, Site, Store, build

BASE = "https://www.mtgo.com"
LEAGUE = "modern-league-2026-12-019171"
CHALLENGE = "pauper-challenge-32-2026-11-3012805432"
ITEM = Item(LEAGUE, f"{BASE}/decklist/{LEAGUE}", date(2026, 12, 1), f"events/{LEAGUE}")
WHOLE = (
    b'<html><script>window.MTGO.decklists.data = {"decklists": [{"player": '
    b'"a"}]};</script></html>'
)
BARE = (
    b'<html><script>window.MTGO.decklists.data = {"event_id": "9171"};</script></html>'
)
INDEX = (
    f'<a href="/decklist/{LEAGUE}">League</a> <a '
    f'href="{BASE}/decklist/{CHALLENGE}">Challenge</a><a '
    f'href="/decklist/{LEAGUE}">again</a> <a href="/decklist/vintage-special">no '
    "date</a>"
).encode()
DECEMBER = f"{BASE}/decklists/2026/12"
HOUR = timedelta(hours=1)


def source_with(pages, state=None, store=None, now=NOW):
    site = Site(pages)
    return build("mtgo", site, store, state, now), site


def fetch(page, state=None):
    source, _site = source_with({ITEM.url: page}, state)
    return source.fetch(ITEM), source


def owing() -> State:
    return State(owed={LEAGUE: Owed(day=ITEM.day, found=NOW - HOUR)})


@pytest.mark.parametrize("case", support.SHARED)
def test_an_event_page_comes_to_each_outcome_every_source_shares(case):
    support.shared(case, "mtgo", lambda source: ITEM, WHOLE)


def test_an_event_page_with_deck_lists_is_a_list_and_teaches_when_its_kind_is_ready():
    fetched, source = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert source.state.sweep["ages"] == {"league": 36.0}
    assert source.state.sweep["whole"] == "2026-12-02T12:00:00Z"


def test_an_event_the_site_says_is_not_there_is_empty_counts_as_a_miss_and_stays_owed():
    fetched, source = fetch((404, b"Not found"), owing())

    assert fetched.outcome is Outcome.EMPTY
    assert source.state.owed[LEAGUE].misses == 1
    assert source.state.owed[LEAGUE].last == "empty"


@pytest.mark.parametrize(
    "page",
    [BARE, b"<html>Loading</html>", b'window.MTGO.decklists.data = {"decklists": [}'],
)
def test_a_page_without_its_deck_lists_is_partial_and_asked_again_at_the_next_run(
    page,
):
    fetched, source = fetch(page, owing())

    assert fetched.outcome is Outcome.PARTIAL
    assert "without its deck lists" in fetched.detail
    assert source.state.owed[LEAGUE].warm()
    assert source.state.owed[LEAGUE].asks == 1
    assert source.state.owed[LEAGUE].misses == 0


def test_a_403_is_a_request_to_pause_and_does_not_count_against_the_event():
    fetched, source = fetch((403, b"Forbidden"), owing())

    assert fetched.outcome is Outcome.THROTTLED
    assert source.state.owed[LEAGUE].asks == 0


def test_discovering_reads_one_index_page_and_owes_each_dated_event_not_stored():
    source, site = source_with(
        {DECEMBER: INDEX}, store=Store().keep(f"events/{CHALLENGE}")
    )

    found = source.discover()

    assert site.urls == [DECEMBER]
    assert found.fetched.outcome is Outcome.LIST
    assert found.fetched.detail == "1 links name no date and were left out"
    assert found.items == (ITEM,)
    assert list(source.state.owed) == [LEAGUE]
    assert source.state.owed[LEAGUE].day == date(2026, 12, 1)
    assert source.state.sweep["months"]["2026-12"] == {
        "read": "2026-12-02T12:00:00Z",
        "events": 2,
    }


def test_the_next_run_reads_the_month_just_ended_then_walks_back_a_month_at_a_time():
    source, site = source_with(
        {
            DECEMBER: INDEX,
            f"{BASE}/decklists/2026/11": INDEX,
            f"{BASE}/decklists/2026/10": INDEX,
        }
    )

    for _v in range(4):
        source.discover()

    assert site.urls == [
        DECEMBER,
        f"{BASE}/decklists/2026/11",
        f"{BASE}/decklists/2026/10",
        f"{BASE}/decklists/2026/09",
    ]


def test_a_new_month_that_lists_nothing_is_read_and_an_older_one_is_a_failed_try():
    young, _site = source_with({DECEMBER: b"<html>No events yet</html>"})
    old, _site = source_with(
        {f"{BASE}/decklists/2026/12": INDEX}, now=NOW + timedelta(hours=1)
    )
    old.state.sweep["months"] = {
        "2026-12": {"read": "2026-12-02T12:30:00Z", "events": 2}
    }

    first = young.discover()
    second = old.discover()

    assert first.fetched.outcome is Outcome.EMPTY
    assert young.state.sweep["months"]["2026-12"]["events"] == 0
    assert second.fetched.request.url == f"{BASE}/decklists/2026/11"
    assert second.fetched.outcome is Outcome.EMPTY, "an unknown address is a 404 here"
    november = old.state.sweep["months"]["2026-11"]
    assert states.read_owed(november["miss"]).misses == 1
    assert november["empty_days"] == ["2026-12-02"], (
        "a 404 is believed: the month lists nothing that day"
    )


def test_a_failed_index_answer_is_retried_and_a_throttled_one_counts_for_nothing():
    failing, _site = source_with({DECEMBER: (500, b"")})
    throttled, _site = source_with({DECEMBER: (429, b"")})

    assert failing.discover().fetched.outcome is Outcome.TRANSPORT
    assert states.read_owed(failing.state.sweep["months"]["2026-12"]["miss"]).warm()
    assert throttled.discover().fetched.outcome is Outcome.THROTTLED
    assert throttled.state.sweep["months"] == {}


def test_owed_events_go_newest_first_as_the_pace_allows_and_kept_ones_drop_out():
    state = State(
        owed={
            "modern-league-2026-11-289001": Owed(day=date(2026, 11, 28), found=NOW),
            "modern-league-2026-11-299002": Owed(day=date(2026, 11, 29), found=NOW),
            "modern-league-2026-11-299010": Owed(day=date(2026, 11, 29), found=NOW),
            CHALLENGE: Owed(day=date(2026, 11, 30), found=NOW),
        }
    )
    source, _site = source_with({}, state, Store().keep(f"events/{CHALLENGE}"))

    assert [item.key for item in source.owed()] == ["modern-league-2026-11-299010"], (
        "a run starts at one page"
    )
    state.pace.level = 3
    assert [item.key for item in source.owed()] == [
        "modern-league-2026-11-299010",
        "modern-league-2026-11-299002",
        "modern-league-2026-11-289001",
    ]
    assert CHALLENGE not in state.owed


def test_an_event_younger_than_its_kind_was_ever_served_whole_waits_without_a_request():
    state = owing()
    state.sweep["ages"] = {"league": 40.0}
    source, _site = source_with({}, state)

    assert source.owed() == []
    state.sweep["ages"] = {"league": 30.0, "challenge": 90.0}
    assert [item.key for item in source.owed()] == [LEAGUE]


def test_only_a_recent_event_teaches_when_its_kind_is_ready():
    ages = {}

    mtgo.learn(ages, "modern-league-2026-10-019171", NOW)
    assert ages == {}
    mtgo.learn(ages, LEAGUE, NOW)
    mtgo.learn(ages, "modern-league-2026-12-029172", NOW)
    mtgo.learn(ages, LEAGUE, NOW)
    assert ages == {"league": 12.0}


def test_a_slug_gives_its_name_date_number_and_kind_and_one_without_a_date_gives_none():
    assert mtgo.parse(CHALLENGE) == (
        "pauper-challenge-32",
        date(2026, 11, 30),
        12805432,
    )
    assert mtgo.kind(CHALLENGE) == "challenge"
    assert mtgo.kind("vintage-special-2026-11-301") == "other"
    assert mtgo.parse("vintage-special") is None
    assert mtgo.parse("modern-league-2026-13-459171") is None


def month(read: datetime, events: int = 0, empty_days: int = 0) -> dict:
    days = [
        (read.date() - timedelta(days=day)).isoformat() for day in range(empty_days)
    ]
    return {"read": times.stamp(read), "events": events, "empty_days": days}


def test_the_current_month_is_reread_after_an_hour_and_a_month_just_ended_as_often():
    read = {
        "2026-12": month(NOW - timedelta(minutes=30), 5),
        "2026-11": month(NOW - timedelta(minutes=30), 9),
    }
    for year, at in ((2026, 10), (2026, 9), (2026, 8)):
        read[mtgo.label((year, at))] = month(NOW, 0, 3)
    read["2026-07"] = month(NOW)

    assert mtgo.next_index(read, NOW) is None
    assert mtgo.next_index(read, NOW + HOUR) == (2026, 12)
    read["2026-12"] = month(NOW + HOUR, 5)
    assert mtgo.next_index(read, NOW + HOUR) == (2026, 11)
    later = datetime(2026, 12, 20, tzinfo=UTC)
    read["2026-12"] = month(later, 5)
    read["2026-07"] = month(later)
    assert mtgo.next_index(read, later) is None, (
        "a month that ended weeks ago is no longer read hourly"
    )


def test_the_walk_back_stops_at_months_believed_empty_yet_looks_past_now_and_then():
    months = {"2026-11": month(NOW, 9)}
    assert mtgo.sweep_next(months, NOW) == (2026, 10)
    for at in (10, 9, 8):
        months[f"2026-{at:02d}"] = month(NOW, 0, 1)
    assert mtgo.sweep_next(months, NOW) is None, "it waits until each is believed empty"
    for at in (10, 9, 8):
        months[f"2026-{at:02d}"] = month(NOW, 0, 3)
    assert mtgo.sweep_next(months, NOW) == (2026, 7)
    months["2026-07"] = month(NOW)
    assert mtgo.sweep_next(months, NOW + timedelta(days=6)) is None
    assert mtgo.sweep_next(months, NOW + timedelta(days=7)) == (2026, 7)


def test_an_older_month_whose_index_failed_is_reread_when_due_unless_believed_empty():
    failed = Owed(day=date(2026, 9, 30), found=NOW - timedelta(days=9))
    for _v in range(3):
        failed.tried(NOW - timedelta(days=8), "transport")
    read = {key: month(NOW, 5) for key in ("2026-12", "2026-11", "2026-10")}
    read["2026-09"] = {"miss": states.owed_table(failed), "empty_days": []}

    assert mtgo.next_index(read, NOW) == (2026, 9)
    read["2026-09"]["empty_days"] = ["2026-11-28", "2026-11-29", "2026-11-30"]
    assert mtgo.next_index(read, NOW) != (2026, 9)
