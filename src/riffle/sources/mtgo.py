"""mtgo.com: event pages, found through an index page for each month.

The site builds a page when it is first asked and serves it whole for about an hour
after, so a first answer without its deck lists is the usual one, not a fault: the event
is owed and asked again. Requests are few. Each run reads at most one index page (the
current month often, a month just ended as often, then one older month at a time back
through the archive) and asks as many owed events as the source's pace allows.

How long after its date each kind of event is first served whole is learned, and a
younger event waits without a request. What the provider keeps for itself is in the
state's ``sweep``: each month's reading, the learned ages, and when a page last came
whole.
"""

import json
import re
from datetime import UTC, date, datetime, timedelta
from typing import Any

from riffle.common import times
from riffle.sources import queue
from riffle.sources.contract import KEEPS, Discovered, Feed, Fetched, Item, Outcome
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import Source
from riffle.sources.queue import Owed
from riffle.sources.state import owed_table, read_owed

SLUG = re.compile(r"(?P<name>[a-z0-9-]+?)-(?P<date>\d{4}-\d{2}-\d{2})(?P<id>\d+)")
LINK = re.compile(r'href="(?:https?://(?:www\.)?mtgo\.com)?/decklist/([a-z0-9-]+)"')
DATA = re.compile(r"window\.MTGO\.decklists\.data\s*=\s*")
KINDS = ("league", "showcase", "qualifier", "preliminary", "challenge")
EVENT_PATH = re.compile(r"decklist/([a-z0-9-]+)")
INDEX_PATH = re.compile(r"decklists/(\d{4})/(\d{2})")
EVENTS = "events/"
INDEXES = "index/"
HTML = "text/html"

PENDING_DAYS = 3
NEW_MONTH_DAYS = 2
REREAD = timedelta(hours=1)
RECENT_MONTH = timedelta(days=7)
SWEEP_END = 3
EMPTY_DAYS = 3
PROBE = timedelta(days=7)
SERVING = timedelta(minutes=30)

Month = tuple[int, int]


def parse(slug: str) -> tuple[str, date, int] | None:
    """Split an event's slug into name, date, and number; None when it has no date."""
    found = SLUG.fullmatch(slug)
    try:
        return (
            None
            if found is None
            else (found["name"], date.fromisoformat(found["date"]), int(found["id"]))
        )
    except ValueError:
        return None


def kind(slug: str) -> str:
    """Name the kind of event a slug is for."""
    return next((kind for kind in KINDS if kind in slug), "other")


def number(slug: str) -> int:
    """Return an event's number, by which events of one day are ordered."""
    parsed = parse(slug)
    return parsed[2] if parsed else 0


def links(page: str) -> tuple[list[str], int]:
    """Return the dated events an index page links to, in order.

    Also count the links that have no date.
    """
    slugs = list(dict.fromkeys(LINK.findall(page)))
    dated = [slug for slug in slugs if parse(slug)]
    return dated, len(slugs) - len(dated)


def lists(page: str) -> dict[str, Any] | None:
    """Return an event page's data when it holds deck lists; None otherwise."""
    found = DATA.search(page)
    try:
        data = (
            None
            if found is None
            else json.JSONDecoder().raw_decode(page, found.end())[0]
        )
    except ValueError:
        return None
    return data if isinstance(data, dict) and data.get("decklists") else None


def before(month: Month) -> Month:
    """Return the month before a month."""
    year, at = month
    return (year - 1, 12) if at == 1 else (year, at - 1)


def label(month: Month) -> str:
    """Write a month as its key: ``2026-11``."""
    return f"{month[0]:04d}-{month[1]:02d}"


def _whole(seen: dict[str, Any]) -> bool:
    return bool(seen.get("events"))


def _miss(seen: dict[str, Any]) -> Owed | None:
    return read_owed(seen["miss"]) if seen.get("miss") else None


def _settled(seen: dict[str, Any]) -> bool:
    """Say whether a month is believed empty: no events listed on several days."""
    return not _whole(seen) and len(seen.get("empty_days", ())) >= EMPTY_DAYS


def _last_asked(seen: dict[str, Any]) -> datetime | None:
    miss = _miss(seen)
    asked = [
        seen.get("read"),
        times.stamp(miss.last_try) if miss and miss.last_try else None,
    ]
    return max((times.parse(at) for at in asked if at), default=None)


def sweep_next(months: dict[str, dict[str, Any]], now: datetime) -> Month | None:
    """Return the month the walk back through the archive asks next, if any.

    The walk asks the newest month never asked. Several months in a row that list no
    events end it: until each is believed empty it waits for their retries, and after
    that the next older month is still asked now and then, so the walk goes on if the
    archive turns out to reach further back.
    """
    run, unsettled, month = 0, False, before((now.year, now.month))
    while True:
        seen = months.get(label(month))
        if seen is not None and _whole(seen):
            run, unsettled = 0, False
        elif run < SWEEP_END:
            if seen is None:
                return month
            run, unsettled = run + 1, unsettled or not _settled(seen)
        elif unsettled:
            return None
        else:
            last = None if seen is None else _last_asked(seen)
            return month if last is None or now - last >= PROBE else None
        month = before(month)


def next_index(months: dict[str, dict[str, Any]], now: datetime) -> Month | None:
    """Return the one index page a run reads, if any.

    The current month, or one that ended lately, when it was last asked an hour ago or
    more, or failed in a round that is not over; else an older month whose index failed
    and is due again; else the next month of the walk back.
    """
    current = (now.year, now.month)
    began = datetime(now.year, now.month, 1, tzinfo=UTC)
    near = [current] if now - began > RECENT_MONTH else [current, before(current)]
    for month in near:
        seen = months.get(label(month))
        miss = None if seen is None else _miss(seen)
        last = None if seen is None else _last_asked(seen)
        if (
            seen is None
            or (miss is not None and miss.warm())
            or last is None
            or now - last >= REREAD
        ):
            return month
    names = {label(month) for month in near}
    retries = []
    for key, seen in months.items():
        miss = _miss(seen)
        if (
            key not in names
            and miss is not None
            and miss.due(now)
            and not _whole(seen)
            and not _settled(seen)
        ):
            retries.append((miss.ready(now), key))
    if retries:
        key = max(retries)[1]
        return int(key[:4]), int(key[5:7])
    return sweep_next(months, now)


def too_young(slug: str, day: date, ages: dict[str, float], now: datetime) -> bool:
    """Say whether an event is younger than its kind has ever been when served whole."""
    least = ages.get(kind(slug))
    start = datetime(day.year, day.month, day.day, tzinfo=UTC)
    return least is not None and (now - start) / timedelta(hours=1) < least


def learn(ages: dict[str, float], slug: str, now: datetime) -> None:
    """Take an event served whole now as its kind's youngest yet, when it is.

    Only a recent event says when its kind is ready: one fetched from the backlog would
    teach every newer event to wait as long.
    """
    parsed = parse(slug)
    if parsed is not None:
        start = datetime(parsed[1].year, parsed[1].month, parsed[1].day, tzinfo=UTC)
        hours = (now - start) / timedelta(hours=1)
        if hours < PENDING_DAYS * 24 and hours < ages.get(kind(slug), float("inf")):
            ages[kind(slug)] = round(hours, 2)


class Mtgo(Source):
    """mtgo.com's event pages."""

    name = "mtgo"
    throttles = (403,)

    def _page(self, name: str, path: str) -> Feed:
        base = self.definition.option("base")
        return Feed(
            name, f"{base}/{path}", HTML, int(self.definition.option("page_max_bytes"))
        )

    def _item(self, slug: str, day: date) -> Item:
        feed = self._event(slug)
        return Item(slug, feed.url, day, feed.name)

    def _event(self, slug: str) -> Feed:
        return self._page(EVENTS + slug, f"decklist/{slug}")

    def _index(self, month: Month) -> Feed:
        return self._page(
            INDEXES + label(month), f"decklists/{month[0]}/{month[1]:02d}"
        )

    def named(self, url: str) -> Feed | None:
        """Return the feed kept under an address: an event's page or a month's index."""
        path = url.removeprefix(f"{self.definition.option('base')}/")
        event = EVENT_PATH.fullmatch(path)
        if event is not None:
            return self._event(event[1])
        index = INDEX_PATH.fullmatch(path)
        return None if index is None else self._index((int(index[1]), int(index[2])))

    def _read_index(self, feed: Feed, exchange: Exchange) -> tuple[Reading, list[str]]:
        slugs, undated = links(self.unpacked(feed, exchange).decode(errors="replace"))
        note = f"{undated:,} links name no date and were left out" if undated else ""
        return Reading(
            empty="" if slugs else "the index lists no events", note=note
        ), slugs

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a page for what its kind should hold.

        An index should hold its events, and an event its deck lists.
        """
        if feed.name.startswith(INDEXES):
            return self._read_index(feed, exchange)[0]
        if lists(self.unpacked(feed, exchange).decode(errors="replace")) is not None:
            return Reading()
        return Reading(missing="the page came without its deck lists")

    def _kept(self, slug: str) -> bool:
        """Say whether the store holds an event's page."""
        return bool(self.known.made(EVENTS + slug))

    def _serving(self, now: datetime) -> bool:
        """Say whether a page came whole lately, so an empty answer is believed."""
        whole = self.state.sweep.get("whole")
        return whole is not None and now - times.parse(whole) < SERVING

    def discover(self) -> Discovered | None:
        """Read the one index page due, if any; the events it lists become owed."""
        now = self.clock()
        months = self.state.sweep.setdefault("months", {})
        month = next_index(months, now)
        if month is None:
            return None
        key = label(month)
        feed = self._index(month)
        first = date(month[0], month[1], 1)
        before_next = (month[0] + month[1] // 12, month[1] % 12 + 1, 1)
        young = (now.date() - first).days < NEW_MONTH_DAYS
        found: list[str] = []

        def read(exchange: Exchange) -> Reading:
            reading, slugs = self._read_index(feed, exchange)
            found.extend(slugs)
            return reading

        seen = months.get(key, {})
        miss = _miss(seen) or Owed(
            day=date(*before_next) - timedelta(days=1), found=now
        )
        warm = miss.ready(now)
        fetched = self.ask(feed, read)
        outcome = fetched.outcome
        if outcome in KEEPS or (outcome is Outcome.EMPTY and young):
            months[key] = {"read": times.stamp(now), "events": len(found)}
        elif outcome is Outcome.NOT_MODIFIED:
            months[key] = {**seen, "read": times.stamp(now)}
        elif outcome is not Outcome.THROTTLED:
            miss.tried(now, outcome.value, miss=fetched.status == 404)
            days = set(seen.get("empty_days", ()))
            if outcome is Outcome.EMPTY and (
                fetched.status == 404 or (warm and self._serving(now))
            ):
                days.add(now.date().isoformat())
            months[key] = {**seen, "miss": owed_table(miss), "empty_days": sorted(days)}
        new = []
        for slug in found:
            parsed = parse(slug)
            if (
                parsed is not None
                and slug not in self.state.owed
                and not self._kept(slug)
            ):
                self.state.owed[slug] = Owed(day=parsed[1], found=now)
                new.append(self._item(slug, parsed[1]))
        return Discovered(tuple(new), fetched, feed.name)

    def owed(self) -> list[Item]:
        """List owed events due a try, as many as the pace allows, in the order to ask.

        An event the store holds is no longer owed. One too young for its kind waits.
        """
        now = self.clock()
        for slug in [slug for slug in self.state.owed if self._kept(slug)]:
            del self.state.owed[slug]
        ages = self.state.sweep.get("ages", {})
        ripe = {
            slug: owed
            for slug, owed in self.state.owed.items()
            if not too_young(slug, owed.day, ages, now)
        }
        in_turn = True if self.definition.options.get("oldest_in_turn") else None
        due = queue.order(ripe, now, in_turn, number)
        room = self.state.pace.room(now, self.definition.limits)
        return [self._item(slug, ripe[slug].day) for slug in due[:room]]

    def fetch(self, item: Item) -> Fetched:
        """Ask for one event page.

        A page without its lists is a failed try and stays owed.
        """
        now = self.clock()
        feed = self._event(item.key)

        def read(exchange: Exchange) -> Reading:
            reading = self.read(feed, exchange)
            if not reading.missing:
                return reading
            pending = (now.date() - item.day).days < PENDING_DAYS
            why = (
                "the event is young and its lists are not up yet"
                if pending
                else "the site has not built it"
            )
            return Reading(missing=f"{reading.missing}: {why}")

        fetched = self.ask(feed, read)
        owed = self.state.owed.get(item.key)
        if fetched.outcome in KEEPS:
            learn(self.state.sweep.setdefault("ages", {}), item.key, now)
            self.state.sweep["whole"] = times.stamp(now)
        elif owed is not None and fetched.outcome is not Outcome.THROTTLED:
            owed.tried(
                now, fetched.outcome.value, miss=fetched.outcome is Outcome.EMPTY
            )
        return fetched
