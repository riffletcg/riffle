import json
from dataclasses import replace
from datetime import timedelta

import httpx
import pytest

from riffle import captures
from riffle.captures import records
from riffle.common import files, hashing, times
from riffle.common.errors import Locked, Unreadable
from riffle.sources import PROVIDERS, Outcome
from tests.providers import test_cardkingdom, test_mtgo
from tests.providers.support import NOW, defined, served
from tests.unit.captures.support import DAY, TARGETS, Clock, collect, keep, last

MINUTE = timedelta(minutes=1)
ROBOTS = "https://manapool.com/robots.txt"


def state(root, name, file):
    return json.loads((files.layout(root).state(name) / file).read_text())["data"]


def test_every_source_a_collector_asks_has_a_feed_these_tests_drive_through_the_loop():
    assert set(TARGETS) == {name for name in PROVIDERS if not defined(name).held}


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_new_content_is_a_list_kept_whole_with_the_request_that_asked_for_it(
    name, tmp_path
):
    target = TARGETS[name]

    done = collect(name, target.site(), tmp_path)

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.LIST, attempt.detail
    (capture,) = captures.captures(name, target.feed, root=tmp_path)
    assert capture.record == attempt.record
    assert captures.read(capture, root=tmp_path) == target.whole
    assert attempt in captures.attempts(name, target.feed, root=tmp_path)
    file = tmp_path / capture.store / "warc" / capture.file
    asked = next(
        seen
        for seen in records.scan(file)
        if seen.offset + seen.length == capture.offset
    )
    request = records.load(file, asked.offset)
    assert request.kind == records.REQUEST
    assert request.fields["WARC-Concurrent-To"] == capture.record
    assert request.fields["WARC-Target-URI"] == target.url


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_an_answer_that_holds_nothing_is_empty_and_keeps_nothing(name, tmp_path):
    target = TARGETS[name]

    done = collect(name, target.site((404, b"nothing here")), tmp_path)

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.EMPTY
    assert (attempt.status, attempt.record) == (404, None)
    assert captures.captures(name, target.feed, root=tmp_path) == []
    assert target.feed in state(tmp_path, name, "empties.json")


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_the_bytes_of_the_last_capture_again_are_unchanged_and_kept_as_a_pointer(
    name, tmp_path
):
    target = TARGETS[name]
    keep(tmp_path, target, NOW - DAY)

    done = collect(name, target.site(), tmp_path)

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.UNCHANGED, attempt.detail
    first, again = captures.captures(name, target.feed, root=tmp_path)
    assert (again.kind, again.refers_to, again.sha256) == (
        records.REVISIT,
        first.record,
        first.sha256,
    )
    assert captures.read(again, root=tmp_path) == target.whole
    assert again.length < 2000, (
        "a revisit holds the answer's headers and no second copy of the body"
    )


def conditional(target):
    """Serve a target whole with an ETag, and a 304 to a request naming that ETag."""

    def page(request):
        if request.headers.get("If-None-Match") == '"kept"':
            return served(304)
        return served(200, target.whole, {"ETag": '"kept"'})

    return target.site(page)


# GoatBots, Scryfall, and tcgcsv read a stamp first and ask nothing for a feed whose
# stamp is kept.
@pytest.mark.parametrize(
    "name", sorted(set(TARGETS) - {"goatbots", "scryfall", "tcgcsv"})
)
def test_a_304_to_the_etag_of_the_last_capture_is_not_modified(name, tmp_path):
    target = TARGETS[name]
    collect(name, conditional(target), tmp_path)
    site = conditional(target)

    done = collect(name, site, tmp_path, Clock(NOW + DAY))

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.NOT_MODIFIED, attempt.detail
    assert attempt.record is None
    assert len(captures.captures(name, target.feed, root=tmp_path)) == 1
    assert state(tmp_path, name, "etags.json")[target.feed] == {
        "etag": '"kept"',
        "sha256": hashing.sha256(target.whole),
    }


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_an_etag_whose_body_the_store_lacks_is_never_sent_and_the_feed_is_fetched_whole(
    name, tmp_path
):
    target = TARGETS[name]
    kept_elsewhere = {"etag": '"kept"', "sha256": hashing.sha256(target.whole)}
    files.write_json(
        files.layout(tmp_path).state(name) / "etags.json",
        {"version": 1, "data": {target.feed: kept_elsewhere}},
    )
    site = conditional(target)

    done = collect(name, site, tmp_path)

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.LIST, attempt.detail
    assert all("If-None-Match" not in request.headers for request in site.asked)
    (capture,) = captures.captures(name, target.feed, root=tmp_path)
    assert captures.read(capture, root=tmp_path) == target.whole


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_a_throttle_is_recorded_and_its_pause_outlives_the_run(name, tmp_path):
    target = TARGETS[name]
    clock = Clock()
    done = collect(
        name, target.site((429, b"slow down", {"Retry-After": "120"})), tmp_path, clock
    )

    attempt = last(done, target.feed)
    until = clock.now + timedelta(seconds=120)
    assert attempt.outcome == Outcome.THROTTLED
    assert attempt.not_before == until
    assert state(tmp_path, name, "not_before.json") == {target.feed: times.stamp(until)}

    early = target.site()
    waiting = collect(name, early, tmp_path, Clock(until - MINUTE))

    assert early.urls == [], (
        "a run that starts inside the pause asks the source nothing"
    )
    assert waiting.attempts == []
    assert waiting.skipped[0].until == until

    later = collect(name, target.site(), tmp_path, Clock(until + MINUTE))

    assert last(later, target.feed).outcome == Outcome.LIST


def test_a_throttle_without_a_wait_named_stops_the_run_asking_the_source_anything_more(
    tmp_path,
):
    target = TARGETS["manapool"]
    site = target.site((429, b"slow down"))
    site.pages["https://manapool.com/api/v1/prices/variants"] = target.whole

    done = collect("manapool", site, tmp_path)

    assert site.urls == [ROBOTS, target.url]
    assert last(done, target.feed).outcome == Outcome.THROTTLED
    assert [skipped.feed for skipped in done.skipped] == ["variants", "sealed"]
    assert all(skipped.why.startswith("paused") for skipped in done.skipped)
    assert state(tmp_path, "manapool", "pace.json")["paused_until"] == times.stamp(
        done.skipped[0].until
    )


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_no_answer_is_a_transport_failure_and_backs_the_source_off(name, tmp_path):
    target = TARGETS[name]

    done = collect(name, target.site(httpx.ConnectTimeout("timed out")), tmp_path)

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.TRANSPORT
    assert (attempt.status, attempt.bytes, attempt.detail) == (None, None, "timed out")
    assert state(tmp_path, name, "pace.json")["failures"] == 1
    assert done.failed == [attempt]


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_an_answer_that_is_not_the_whole_thing_is_partial_and_says_what_is_missing(
    name, tmp_path
):
    target = TARGETS[name]
    half = (
        200,
        target.whole[: len(target.whole) // 2],
        {"Content-Length": str(len(target.whole))},
    )

    done = collect(name, target.site(half), tmp_path)

    attempt = last(done, target.feed)
    assert attempt.outcome == Outcome.PARTIAL
    assert "short of" in attempt.detail
    assert attempt.bytes == len(target.whole) // 2
    assert captures.captures(name, target.feed, root=tmp_path) == []


@pytest.mark.parametrize("name", sorted(TARGETS))
def test_a_second_run_finds_nothing_new(name, tmp_path):
    target = TARGETS[name]
    clock = Clock()
    # A queue source asks an owed item or two a run, so it takes a few runs to catch up.
    for _v in range(3):
        collect(name, target.site(), tmp_path, clock)
        clock.now += timedelta(hours=2)
    kept = [
        capture
        for capture in captures.captures(name, root=tmp_path)
        if capture.kind != records.REVISIT
    ]

    site = target.site()
    again = collect(name, site, tmp_path, clock)

    assert again.kept == []
    assert again.failed == []
    assert [
        c for c in captures.captures(name, root=tmp_path) if c.kind != records.REVISIT
    ] == kept
    assert site.urls, "the source was asked, and had nothing new"


def test_two_runs_of_one_source_never_write_at_once(tmp_path):
    target = TARGETS["manapool"]
    site = target.site()

    def page(request):
        with pytest.raises(Locked, match="another run is doing this work"):
            collect("manapool", target.site(), tmp_path)
        return served(200, target.whole)

    site.pages[target.url] = page

    done = collect("manapool", site, tmp_path)

    assert last(done, target.feed).outcome == Outcome.LIST


def test_the_space_between_two_requests_is_waited_out_and_nothing_longer_is(tmp_path):
    target = TARGETS["manapool"]
    clock = Clock()

    done = collect("manapool", target.site(), tmp_path, clock)

    assert len(done.attempts) == 4, "robots.txt and the three price lists"
    assert clock.waits == [5.0, 5.0, 5.0], (
        "the definition's gap, before each request after the first"
    )
    assert done.skipped == []


def test_a_days_budget_that_runs_out_stops_the_asking_until_tomorrow(tmp_path):
    target = TARGETS["tcgcsv"]
    described = defined("tcgcsv")
    described = replace(described, limits=replace(described.limits, daily=4))
    site = target.site()

    done = collect("tcgcsv", site, tmp_path, described=described)

    tomorrow = NOW.replace(hour=0) + DAY
    assert len(site.urls) == 4
    assert {skipped.until for skipped in done.skipped} == {tomorrow}
    assert "the day's budget of 4 requests is spent" in {
        skipped.why for skipped in done.skipped
    }
    assert sum(state(tmp_path, "tcgcsv", "budget.json")["2026-12-02"].values()) == 4

    same_day = target.site()
    collect("tcgcsv", same_day, tmp_path, Clock(NOW + 6 * 60 * MINUTE), described)
    next_day = target.site()
    collect("tcgcsv", next_day, tmp_path, Clock(tomorrow + MINUTE), described)

    assert same_day.urls == [], (
        "the count is on disk, so a later run that day asks nothing"
    )
    assert len(next_day.urls) == 4


def test_an_address_robots_txt_disallows_is_never_asked_and_the_run_says_so(tmp_path):
    target = TARGETS["manapool"]
    site = target.site()
    site.pages[ROBOTS] = b"User-agent: *\nDisallow: /api/v1/prices/singles\n"

    done = collect("manapool", site, tmp_path)

    attempt = last(done, target.feed)
    assert target.url not in site.urls
    assert attempt.outcome == Outcome.PARTIAL
    assert attempt.detail == "not asked: the robots.txt of manapool.com disallows it"
    assert done.notices == [
        f"{target.url} was not asked: the robots.txt of manapool.com disallows it"
    ]
    assert last(done, "variants").outcome == Outcome.EMPTY, (
        "an address the file allows is asked"
    )
    (kept,) = captures.captures("manapool", "robots/manapool.com", root=tmp_path)
    assert captures.read(kept, root=tmp_path) == site.pages[ROBOTS]


def test_a_recorded_exception_lets_a_disallowed_address_be_asked(tmp_path):
    target = TARGETS["manapool"]
    site = target.site()
    site.pages[ROBOTS] = b"User-agent: *\nDisallow: /\n"

    done = collect("manapool", site, tmp_path, exceptions=[target.url])

    assert last(done, target.feed).outcome == Outcome.LIST
    assert last(done, "sealed").outcome == Outcome.PARTIAL


def test_robots_txt_is_read_once_a_day_and_a_host_that_cannot_serve_it_is_not_asked(
    tmp_path,
):
    target = TARGETS["manapool"]
    clock = Clock()
    first = target.site()
    collect("manapool", first, tmp_path, clock)
    clock.now += timedelta(hours=23)
    same_day = target.site()
    collect("manapool", same_day, tmp_path, clock)
    clock.now += timedelta(hours=2)
    down = target.site()
    down.pages[ROBOTS] = (503, b"busy")

    done = collect("manapool", down, tmp_path, clock)

    assert first.urls[0] == ROBOTS
    assert ROBOTS not in same_day.urls
    assert down.urls == [ROBOTS]
    assert last(done, "robots/manapool.com").outcome == Outcome.TRANSPORT
    assert done.skipped[0].why.startswith("paused")


def test_with_a_firing_interval_a_feed_is_asked_only_when_due_by_its_learned_cadence(
    tmp_path,
):
    target = TARGETS["manapool"]
    for days in range(16, 0, -1):
        keep(tmp_path, target, NOW - days * DAY, b"%d" % days)
    every = 5 * MINUTE
    early = target.site()

    waiting = collect(
        "manapool", early, tmp_path, Clock(NOW - DAY + 10 * MINUTE), every=every
    )

    skipped = next(
        skipped for skipped in waiting.skipped if skipped.feed == target.feed
    )
    assert target.url not in early.urls
    assert (skipped.why, skipped.until) == ("not due yet", NOW - DAY + 60 * MINUTE)

    due = collect(
        "manapool", target.site(), tmp_path, Clock(NOW - DAY + 61 * MINUTE), every=every
    )

    attempt = last(due, target.feed)
    assert attempt.outcome == Outcome.LIST
    assert attempt.due == NOW - DAY + 60 * MINUTE
    assert (
        captures.attempts("manapool", target.feed, root=tmp_path)[-1].due == attempt.due
    )


def test_a_queue_source_reads_its_index_then_asks_owed_items_and_earns_a_second_one(
    tmp_path,
):
    target = TARGETS["mtgo"]
    clock = Clock()

    first = collect("mtgo", target.site(), tmp_path, clock)
    clock.now += timedelta(hours=2)
    second = collect("mtgo", target.site(), tmp_path, clock)

    events = [
        attempt.feed
        for attempt in first.kept + second.kept
        if attempt.feed.startswith("events/")
    ]
    assert [attempt.feed for attempt in first.attempts][:2] == [
        "robots/www.mtgo.com",
        target.feed,
    ]
    assert sorted(events) == sorted(
        f"events/{slug}" for slug in (test_mtgo.LEAGUE, test_mtgo.CHALLENGE)
    )
    assert len(first.kept) == 2, "the index and one event: a run starts by asking one"
    assert state(tmp_path, "mtgo", "pace.json")["level"] == 3


def test_a_check_costing_a_request_and_finding_nothing_new_is_on_record_as_not_modified(
    tmp_path,
):
    target = TARGETS["cardkingdom"]
    keep(tmp_path, target, test_cardkingdom.MADE)
    site = target.site()

    done = collect("cardkingdom", site, tmp_path)

    attempt = last(done, target.feed)
    assert site.urls.count(target.url) == 1, (
        "the start of the list was read, and the list was not fetched"
    )
    assert (attempt.outcome, attempt.status, attempt.record) == (
        Outcome.NOT_MODIFIED,
        200,
        None,
    )
    assert attempt.detail == "checked, not fetched: the list made then is kept"
    assert state(tmp_path, "cardkingdom", "pace.json")["recent"]


def test_seven_empty_answers_in_a_row_are_something_the_run_tells_a_person(tmp_path):
    target = TARGETS["manapool"]
    clock = Clock()
    for _v in range(7):
        done = collect(
            "manapool", target.site((200, b'{"meta": {}, "data": []}')), tmp_path, clock
        )
        clock.now += DAY

    assert [
        notice
        for notice in done.notices
        if notice.startswith("singles has held nothing 7 times")
    ]


def test_state_that_cannot_be_read_stops_the_run_and_is_left_as_it_is(tmp_path):
    target = TARGETS["manapool"]
    broken = files.layout(tmp_path).state("manapool") / "pace.json"
    broken.parent.mkdir(parents=True)
    broken.write_text("{not json")
    site = target.site()

    with pytest.raises(Unreadable, match=r"pace\.json"):
        collect("manapool", site, tmp_path)

    assert site.urls == []
    assert broken.read_text() == "{not json"
