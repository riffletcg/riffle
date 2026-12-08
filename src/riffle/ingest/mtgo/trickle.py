"""Collect MTGO pages in bounded runs and keep the backfill moving.

mtgo.com builds a page when it's first asked for. A build that takes more than about 30
seconds answers with a page without lists, or a redirect to /decklists, and the page is
ready for the next request, for under an hour. So a page that fails is asked again at
each of the next two runs (riffle.trickle's rounds), an index that lists nothing is a
failed try like any other, and only a 429, a 403 or a Retry-After pauses the job. An
empty answer on a retry in its round is believed only when a page fetched whole in the
last half hour (the canary) comes back whole again. Any other status is a failed try for
its page alone: the run goes on to the next.

Every request is logged, each one a redirect took included, and counts against the
ceiling. mtgo.com's robots.txt is read once a day, before the first page of a run that
asks for one, and a page it disallows is never asked for. Each event fetched whole is
kept twice: parsed, and as mtgo.com served it.
"""

import time
from collections.abc import Callable
from contextlib import AbstractContextManager
from dataclasses import asdict, dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from typing import Any, NoReturn

from riffle import locks, net, trickle
from riffle.common import files, times
from riffle.common.errors import Unreadable
from riffle.config import data_dir
from riffle.ingest.mtgo import pages as pages_mod
from riffle.ingest.mtgo import storage as storage_mod
from riffle.models.metagame import Event
from riffle.progress import SILENT, Tracker
from riffle.sources import pace as source_pace
from riffle.sources import robots
from riffle.sources.contract import Request
from riffle.sources.http import Exchange

SOURCE = "mtgo"
# An empty page for an event younger than this is waiting for its lists.
PENDING_DAYS = 3
# Only a month this new may list no events.
NEW_MONTH_DAYS = 2
# How often the current month's index is read again.
REREAD = timedelta(hours=1)
# A month that ended this recently is read as often.
RECENT_MONTH = timedelta(days=7)
# Months in a row listing no events end the sweep back through the indexes, once each
# has listed nothing on EMPTY_DAYS different days.
SWEEP_END = 3
EMPTY_DAYS = 3
# After that, the next older month is still asked this often.
PROBE = timedelta(days=7)
# A canary is a page fetched whole this recently.
CANARY_AGE = timedelta(minutes=30)
# Seconds between requests in a run.
GAP = 5.0
# Seconds, any page: an old month's index, like a league, runs to 300 KB and comes
# slowly.
TIMEOUT = 60.0
# The request log's verdicts for an answer with its lists.
WHOLE = ("whole", "canary whole")
# The request log's verdict for robots.txt read; like a whole answer, it is no failure.
ROBOTS = "robots"
# The request log's verdict for a request a redirect took on the way to its answer.
HOP = "redirected"
# mtgo.com dates an event with a day and no zone. The day is read as starting at
# midnight in this zone: a reading, not something the site says, and the learned ages
# are kept in it.
DATE_ZONE = UTC
EPOCH = datetime(1970, 1, 1, tzinfo=UTC)

Month = dict[str, Any]


def _get(url: str) -> net.Answer:
    """Send one request."""
    return net.get_once(url, accept="text/html", timeout=TIMEOUT)


def misses_path() -> Path:
    """Return where builds before the trickle kept old events they had given up on.

    The first trickle run carries its counts into the owed list and deletes it.
    """
    return data_dir() / "mtgo-misses.json"


def months_path() -> Path:
    """Return where each month's index is kept.

    For each month: when it was last read whole and how many events it listed; for one
    not read whole yet, its failed tries (an owed entry) and the days it was believed to
    list nothing.
    """
    return data_dir() / "mtgo-months.json"


def ages_path() -> Path:
    """Return where each kind of event's learned age is kept.

    It is the youngest age, in hours from the start of its date, at which one came back
    whole. No event is asked for younger. Since none is, the age is the earliest seen,
    not the earliest possible: it can't fall.
    """
    return data_dir() / "mtgo-ages.json"


def robots_path() -> Path:
    """Return where mtgo.com's robots.txt rules are kept, as last read."""
    return data_dir() / "mtgo-robots.json"


def _key(y: int, m: int) -> str:
    return f"{y}-{m:02d}"


def _prev(y: int, m: int) -> tuple[int, int]:
    return (y - 1, 12) if m == 1 else (y, m - 1)


def _month_end(y: int, m: int) -> date:
    return (date(y + 1, 1, 1) if m == 12 else date(y, m + 1, 1)) - timedelta(days=1)


def _day_start(day: str) -> datetime:
    """Return when an event's day starts, read in DATE_ZONE."""
    return datetime.fromisoformat(day).replace(tzinfo=DATE_ZONE)


def _whole(seen: Month) -> bool:
    return bool(seen.get("events"))


def _miss(seen: Month) -> trickle.Owed | None:
    """Return a month's failed tries, while it isn't read whole."""
    miss = seen.get("miss")
    try:
        return trickle.Owed(**miss) if isinstance(miss, dict) else None
    except TypeError:
        return None


def _due(entry: trickle.Owed, at: datetime) -> bool:
    """Say whether an entry is due at at; False for one that can't say."""
    try:
        return entry.due(at)
    except ValueError:
        return False


def _settled(seen: Month) -> bool:
    """Say whether a month is believed to list no events.

    It is when nothing was listed on EMPTY_DAYS different days.
    """
    return not _whole(seen) and len(seen.get("empty_days") or ()) >= EMPTY_DAYS


def _last_asked(seen: Month) -> datetime | None:
    miss = _miss(seen)
    asked = [t for t in (seen.get("read"), miss.last_try if miss else None) if t]
    return max((times.parse(t) for t in asked), default=None)


def next_index(months: dict[str, Month], at: datetime) -> tuple[int, int] | None:
    """Return the one index page a run reads, if any.

    It is the current month, or one that ended within RECENT_MONTH, when last asked
    REREAD ago or more, or failed in a round not over yet; else an older month whose
    index failed and is due again; else the sweep's next month.
    """
    current = (at.year, at.month)
    previous = _prev(*current)
    ended = datetime(at.year, at.month, 1, tzinfo=UTC)
    near = [current] if at - ended > RECENT_MONTH else [current, previous]
    for ym in near:
        seen = months.get(_key(*ym))
        if seen is None or ((miss := _miss(seen)) is not None and miss.warm()):
            return ym
        last = _last_asked(seen)
        if last is None or at - last >= REREAD:
            return ym
    return _month_retry(months, at, {_key(*ym) for ym in near}) or sweep_next(
        months, at
    )


def _month_retry(
    months: dict[str, Month], at: datetime, near: set[str]
) -> tuple[int, int] | None:
    """Return an older month whose index failed and is due again.

    It is due as an owed event would be.

    One in its round comes first, then the newest. A month believed empty isn't retried
    here.
    """
    ready = []
    for key, seen in months.items():
        miss = _miss(seen)
        if (
            key not in near
            and miss is not None
            and not _whole(seen)
            and not _settled(seen)
            and _due(miss, at)
        ):
            ready.append((miss.ready(at), key))
    if not ready:
        return None
    key = max(ready)[1]
    return int(key[:4]), int(key[5:7])


def sweep_next(months: dict[str, Month], at: datetime) -> tuple[int, int] | None:
    """Return the month the sweep back through the indexes asks next, if any."""
    return _sweep(months, at)[0]


def _sweep(
    months: dict[str, Month], at: datetime
) -> tuple[tuple[int, int] | None, bool]:
    """Return the sweep back from last month: the month it asks next, if any.

    Also return whether the sweep is done.

    It asks the newest month never asked. SWEEP_END months in a row that list no events
    stop it: until each is believed empty it waits for their retries; then it's done,
    and the next older month is still asked once every PROBE, the sweep going on past it
    if it ever lists events.
    """
    run, unsettled, ym = 0, False, _prev(at.year, at.month)
    while True:
        seen = months.get(_key(*ym))
        if seen is not None and _whole(seen):
            run, unsettled = 0, False
        elif run < SWEEP_END:
            if seen is None:
                return ym, False
            run, unsettled = run + 1, unsettled or not _settled(seen)
        elif unsettled:
            return None, False
        else:
            last = None if seen is None else _last_asked(seen)
            return (ym if last is None or at - last >= PROBE else None), True
        ym = _prev(*ym)


def _saved_empty(key: str, seen: Month) -> bool:
    """Say whether an earlier build saved a month as listing no events.

    It counts only when saved past the month's first NEW_MONTH_DAYS.
    """
    try:
        read = date.fromisoformat(seen["read"][:10])
        young = (read - date(int(key[:4]), int(key[5:7]), 1)).days < NEW_MONTH_DAYS
    except (KeyError, TypeError, ValueError):
        return False
    return seen.get("events") == 0 and not young


def _forget_empty(months: dict[str, Month]) -> list[str]:
    """Forget the months an earlier build saved as empty once past their first days.

    Most were mtgo.com's time limit, not an empty month, so each is read again.

    Returns:
        The months forgotten, newest first.
    """
    gone = [key for key, seen in months.items() if _saved_empty(key, seen)]
    for key in gone:
        del months[key]
    return sorted(gone, reverse=True)


def _decklists(body: bytes) -> dict[str, Any] | None:
    """Return the page's data object when it holds lists, else None."""
    try:
        data = pages_mod.extract_data(body.decode("utf-8", errors="replace"))
    except ValueError:
        return None
    return data if isinstance(data, dict) and data.get("decklists") else None


def _location(answer: net.Answer) -> str:
    """Return where an answer sends its asker: its Location, else where it came from."""
    return next(
        (value for name, value in answer.headers if name.lower() == "location"),
        answer.url,
    )


def _redirected(asked: str, answer: net.Answer) -> bool:
    """Say whether an answer is a redirect or from a page other than the one asked."""
    moved = answer.url.rstrip("/").lower() != asked.rstrip("/").lower()
    return 300 <= answer.status < 400 or (answer.status == 200 and moved)


def _event_id(slug: str) -> int:
    parsed = pages_mod.parse_slug(slug)
    return int(parsed[2]) if parsed else 0


def _slug_of(url: str) -> str | None:
    """Return the event an event page's URL names; None for any other page."""
    prefix = f"{pages_mod.BASE}/decklist/"
    return url[len(prefix) :] if url.startswith(prefix) else None


def _learn(ages: dict[str, float], slug: str, at: datetime) -> None:
    """Learn from an event fetched whole at at.

    Its age, in hours from the start of its date, is its kind's when it's the youngest
    yet. Only an event under PENDING_DAYS old says when its kind is ready: one fetched
    from the backlog would teach every newer event to wait as long.
    """
    parsed = pages_mod.parse_slug(slug)
    if parsed is not None:
        kind = pages_mod.classify(parsed[0])
        hours = (at - _day_start(parsed[1])) / timedelta(hours=1)
        if hours < PENDING_DAYS * 24 and (kind not in ages or hours < ages[kind]):
            ages[kind] = round(hours, 2)


def _learned_ages(log: trickle.RequestLog) -> dict[str, float]:
    """Learn the ages from every event page the request log has whole.

    Those are the same fetch times the stored events' raw files hold.
    """
    ages: dict[str, float] = {}
    for r in log.since(EPOCH):
        slug = _slug_of(r.url) if r.verdict == "whole" else None
        if slug:
            _learn(ages, slug, times.parse(r.at))
    return ages


def _ages(saved: dict[str, Any]) -> dict[str, float]:
    """Return the ages a saved file holds.

    Raises:
        Unreadable: An age is not a number of hours.
    """
    if not all(
        isinstance(hours, int | float) and not isinstance(hours, bool)
        for hours in saved.values()
    ):
        raise Unreadable(ages_path(), "holds an age that is not a number of hours")
    return {kind: float(hours) for kind, hours in saved.items()}


def _read_ages(log: trickle.RequestLog) -> dict[str, float]:
    """Read the learned ages.

    They are learned again from the request log when there is no file or it is damaged.
    """
    return trickle.read_state(ages_path(), _ages, lambda: _learned_ages(log))


def _too_young(slug: str, day: str, ages: dict[str, float], at: datetime) -> bool:
    """Say whether an event is younger than any of its kind has ever come back whole."""
    parsed = pages_mod.parse_slug(slug)
    if parsed is None or (kind := pages_mod.classify(parsed[0])) not in ages:
        return False
    return (at - _day_start(day)) / timedelta(hours=1) < ages[kind]


def _waits(
    slug: str, entry: trickle.Owed, ages: dict[str, float], at: datetime
) -> bool:
    """Say whether an owed event is too young to ask for.

    It is False for an event whose day isn't a date.
    """
    try:
        return _too_young(slug, entry.day, ages, at)
    except ValueError:
        return False


def waiting(owed: dict[str, trickle.Owed], ages: dict[str, float], at: datetime) -> int:
    """Count the owed events too young to ask for yet."""
    return sum(_waits(slug, entry, ages, at) for slug, entry in owed.items())


def _in_turn(slugs: list[str], oldest_first: bool) -> list[str]:
    """Take slugs given newest first from each end in turn."""
    out, lo, hi, old = [], 0, len(slugs) - 1, oldest_first
    while lo <= hi:
        if old:
            out.append(slugs[hi])
            hi -= 1
        else:
            out.append(slugs[lo])
            lo += 1
        old = not old
    return out


def due(
    owed: dict[str, trickle.Owed],
    at: datetime,
    undue: list[tuple[str, Exception]] | None = None,
    ages: dict[str, float] | None = None,
    oldest_first: bool | None = None,
) -> list[str]:
    """Return the owed events due a try, in the order a run asks for them.

    First those in a round not over yet whose page was asked for within trickle.READY,
    and so is ready, newest first; then those never asked for, newest first, or, when
    oldest_first isn't None, newest and oldest in turn, from the oldest when it's True;
    then retries after their round, newest first, so one that keeps missing can't hold
    up the rest. One younger than the age at which its kind has ever come back whole
    (ages) waits, at no request. An event that can't say when it's due is left out and
    added to undue, so one bad entry doesn't stop the others.
    """
    warm: list[str] = []
    never: list[str] = []
    cold: list[str] = []
    for slug, o in owed.items():
        try:
            asked = o.due(at) and not _too_young(slug, o.day, ages or {}, at)
        except ValueError as e:
            asked = False
            if undue is not None:
                undue.append((slug, e))
        if asked:
            (never if o.last_try is None else warm if o.ready(at) else cold).append(
                slug
            )

    def newest(slugs: list[str]) -> list[str]:
        return sorted(slugs, key=lambda s: (owed[s].day, _event_id(s)), reverse=True)

    never = newest(never)
    if oldest_first is not None:
        never = _in_turn(never, oldest_first)
    return newest(warm) + never + newest(cold)


def next_try(at: datetime, when: datetime | None) -> str:
    """Say when an owed page is asked for again, from at."""
    if when is None or when <= at:
        return "asked again at the next run"
    hours = round((when - at) / timedelta(hours=1))
    if hours <= 1:
        return "next try in an hour"
    return (
        f"next try in {hours} hours"
        if hours < 48
        else f"next try in {round(hours / 24)} days"
    )


def _lock() -> AbstractContextManager[bool]:
    """Say whether this run holds the trickle; the job and a hand run never overlap."""
    return locks.held(data_dir() / "mtgo-trickle.lock")


def _rules(saved: dict[str, Any]) -> robots.Rules:
    """Return the robots.txt rules a saved file holds.

    Raises:
        Unreadable: The file does not hold rules.
    """
    try:
        groups = tuple(
            (
                tuple(str(name) for name in names),
                tuple(robots.Rule(bool(allow), str(path)) for allow, path in rules),
            )
            for names, rules in saved["groups"]
        )
        return robots.Rules(times.parse(saved["fetched"]), groups)
    except (KeyError, TypeError, ValueError) as e:
        raise Unreadable(
            robots_path(), f"does not hold robots.txt's rules ({e})"
        ) from e


def _read_rules() -> robots.Rules | None:
    """Read mtgo.com's robots.txt rules as last kept; None when there are none."""
    return trickle.read_state(robots_path(), _rules, lambda: None)


def _keep_rules(rules: robots.Rules) -> None:
    groups = [
        [list(names), [[r.allow, r.path] for r in group]]
        for names, group in rules.groups
    ]
    trickle.write_state(
        robots_path(), {"fetched": trickle.stamp(rules.fetched), "groups": groups}
    )


@dataclass
class TrickleResult:
    """What one run did."""

    busy: bool = False
    """Another run held the trickle."""
    paused_until: datetime | None = None
    """Paused by an earlier throttle: nothing asked."""
    why: str = ""
    """What mtgo.com said, for that pause."""
    level: int = 0
    """Pages a run, after this one."""
    budget: int = 0
    """Pages this run could fetch."""
    index: str | None = None
    """The month whose index it read."""
    index_outcome: str = ""
    """What that index came to."""
    listed: int = 0
    """Events that index listed."""
    newly_owed: int = 0
    fetched: list[Event] = field(default_factory=list)
    retried: int = 0
    """Of those fetched, the ones whole on a retry in their round."""
    pending: list[str] = field(default_factory=list)
    """Young events whose lists aren't published yet."""
    missed: list[tuple[str, str, datetime | None]] = field(default_factory=list)
    """Still owed: the event, its outcome, and next try; None while its round lasts."""
    throttled: str | None = None
    """What mtgo.com said, asking for a pause."""
    resume: datetime | None = None
    """When the pause that throttle started ends."""
    stopped: str | None = None
    """Why the run ended early otherwise."""
    broken: list[tuple[str, str]] = field(default_factory=list)
    """Events whose lists wouldn't parse, and why."""
    carried: int = 0
    """Events the old misses file handed to the owed list."""
    raised: bool = False
    """The pace rose a level."""
    set_aside: list[str] = field(default_factory=list)
    """Owed pages whose name holds no real date."""
    undated: list[str] = field(default_factory=list)
    """Names that index listed with no real date."""
    undue: list[tuple[str, Exception]] = field(default_factory=list)
    """Owed events that can't say when they're due."""
    moved: int = 0
    """Stored events moved under their months."""
    forgotten: list[str] = field(default_factory=list)
    """Months saved as empty, to be read again."""
    owed: int = 0
    due: int = 0
    waiting: int = 0
    """Owed events too young to ask for."""


class _Stop(Exception):
    """End a run early.

    A run ends early when throttled, with no answer, on a failed canary, with robots.txt
    unread, or at the ceiling.
    """


class _NoAnswer(_Stop):
    """No answer at all: the page asked for counts it as a failed try."""


class _Failed(_Stop):
    """A failed try for one page, which the run goes past without asking the page again.

    Its message is the try's outcome: another status than a page, missing, a redirect,
    or a pause; or robots.txt disallowing the page, which is then not asked for at all.
    """


@dataclass
class _Trickle:
    get: Callable[[str], net.Answer]
    clock: Callable[[], datetime]
    sleep: Callable[[float], None]
    log: trickle.RequestLog
    pace: trickle.Pace
    owed: dict[str, trickle.Owed]
    months: dict[str, Month]
    ages: dict[str, float]
    res: TrickleResult
    oldest_first: bool | None = None
    """Never-asked events in turn, from this end; None: newest first."""
    rules: robots.Rules | None = None
    """mtgo.com's robots.txt, as last read."""
    room: int = 0
    """Requests the ceiling leaves this run."""
    asked: int = 0
    failed: bool = False
    """An answer this run wasn't whole."""

    def record(
        self, url: str, answer: net.Answer | None, ms: int, verdict: str, note: str = ""
    ) -> None:
        """Log one answer, or a request that had none."""
        status, size = (answer.status, len(answer.body)) if answer else (None, 0)
        self.failed |= verdict not in (*WHOLE, ROBOTS)
        self.log.add(
            trickle.Request(
                trickle.stamp(self.clock()), url, status, size, ms, verdict, note
            )
        )

    def send(self, url: str) -> tuple[net.Answer, int]:
        """Send one request, GAP after the last, while the ceiling has room.

        Every request it takes is logged and counted, a redirect's included. A 429, a
        403, or any answer with a Retry-After pauses the trickle.

        Returns:
            The answer, and how many milliseconds it took.

        Raises:
            _Stop: The ceiling has no room, or mtgo.com asked for a pause.
            _NoAnswer: No answer came.
        """
        if self.asked >= self.room:
            raise _Stop("the last 15 minutes hold as many requests as allowed")
        if self.asked:
            self.sleep(GAP)
        start = time.monotonic()
        try:
            with net.counting() as sent:
                answer = self.get(url)
        except net.FetchError as e:
            self.hops(sent)
            self.record(
                url, None, int((time.monotonic() - start) * 1000), "error", str(e)
            )
            raise _NoAnswer(f"no answer from {url}: {e}") from e
        finally:
            self.asked += max(len(sent), 1)
        self.hops(sent)
        ms = int((time.monotonic() - start) * 1000)
        if answer.status in (429, 403) or answer.retry_after is not None:
            asked = (
                f", Retry-After {answer.retry_after}"
                if answer.retry_after is not None
                else ""
            )
            self.record(url, answer, ms, "throttled", asked.removeprefix(", "))
            at = self.clock()
            until = source_pace.not_before(answer.retry_after, at)
            self.throttle(
                f"mtgo.com answered {answer.status}{asked}",
                None if until is None else until - at,
            )
        return answer, ms

    def hops(self, sent: list[Any]) -> None:
        """Log each request a redirect took before the last, which the caller logs."""
        for hop in sent[:-1]:
            self.log.add(
                trickle.Request(trickle.stamp(hop.at), hop.url, hop.status, 0, 0, HOP)
            )

    def fetch(self, url: str) -> tuple[net.Answer, int]:
        """Ask for one page that robots.txt allows.

        A 200, a 404, and a redirect are answers; a pause ends the run (send).

        Returns:
            The answer, and how many milliseconds it took.

        Raises:
            _Failed: robots.txt disallows the page, or it answered another status.
        """
        self.obey(url)
        answer, ms = self.send(url)
        if answer.status not in (200, 404) and not _redirected(url, answer):
            self.record(url, answer, ms, "error", f"HTTP {answer.status}")
            raise _Failed(f"HTTP {answer.status}")
        return answer, ms

    def obey(self, url: str) -> None:
        """Read robots.txt if a day old or never read, and refuse a page it disallows.

        Raises:
            _Stop: robots.txt can't be read, so nothing is asked.
            _Failed: It disallows the page.
        """
        at = self.clock()
        if self.rules is None or self.rules.stale(at):
            self.rules = self.read_robots(url, at)
        if self.rules.closed:
            raise _Stop(f"nothing asked: {self.rules.closed}")
        if not robots.allowed(url, self.rules):
            raise _Failed("disallowed by robots.txt")

    def read_robots(self, url: str, at: datetime) -> robots.Rules:
        """Ask for the robots.txt governing url; keep its rules if they could be read.

        Rules that couldn't be read disallow everything for this run alone: the next
        asks again.

        Raises:
            _Stop: No answer came, nothing counted against a page.
        """
        address = robots.address(url)
        try:
            answer, ms = self.send(address)
        except _NoAnswer as e:
            raise _Stop(str(e)) from e
        exchange = Exchange(
            request=Request("GET", address, ()),
            status_line=f"HTTP/1.1 {answer.status}",
            headers=answer.headers,
            body=answer.body,
        )
        rules = robots.read(exchange, at)
        self.record(
            address, answer, ms, "error" if rules.closed else ROBOTS, rules.closed
        )
        if not rules.closed:
            _keep_rules(rules)
        return rules

    def throttle(self, why: str, wait: timedelta | None) -> NoReturn:
        """Pause as mtgo.com asked, and end the run."""
        self.res.throttled, self.res.resume = (
            why,
            self.pace.throttled(self.clock(), why, wait),
        )
        raise _Stop(why)

    def canary(self, suspect: str | None) -> str | None:
        """Return the page fetched whole most recently in the last CANARY_AGE.

        Today's events are passed over: mtgo.com may still be adding lists to them.
        """
        at = self.clock()
        today = at.date().isoformat()
        for r in reversed(self.log.since(at - CANARY_AGE)):
            slug = _slug_of(r.url) if r.verdict in WHOLE else None
            parsed = pages_mod.parse_slug(slug) if slug else None
            if parsed and parsed[1] < today and slug != suspect:
                return slug
        return None

    def canary_whole(self, suspect: str | None) -> bool:
        """Say whether an empty answer is believed.

        It is when the canary, asked for again, came back whole.

        False when there's none to ask, or no room under the ceiling. A canary that
        fails ends the run, and nothing counts against the page.
        """
        slug = self.canary(suspect)
        if slug is None or self.asked >= self.room:
            return False
        url = f"{pages_mod.BASE}/decklist/{slug}"
        try:
            answer, ms = self.fetch(url)
        except _Failed as e:
            raise _Stop(f"the canary {slug} failed ({e}); nothing counted") from e
        if _redirected(url, answer):
            where = _location(answer)
            self.record(url, answer, ms, "canary redirect", where)
            raise _Stop(f"the canary {slug} was redirected to {where}; nothing counted")
        if answer.status != 200 or _decklists(answer.body) is None:
            self.record(url, answer, ms, "canary stripped")
            raise _Stop(
                f"the canary {slug} came back without its lists; nothing counted"
            )
        self.record(url, answer, ms, "canary whole")
        return True

    def index(self, y: int, m: int) -> None:
        """Read a month's index.

        Every event it lists that isn't stored joins the owed list. One that lists
        nothing, or answers from another page, is a failed try, retried like an event,
        unless the month is under NEW_MONTH_DAYS old. Listing nothing counts as a day
        believed empty on a 404, or on a retry in its round with the canary whole.
        """
        key, url = _key(y, m), f"{pages_mod.BASE}/decklists/{y}/{m:02d}"
        self.res.index = key
        found = trickle.stamp(self.clock())
        miss = _miss(self.months.get(key, {})) or trickle.Owed(
            day=_month_end(y, m).isoformat(), found=found
        )
        warm = miss.ready(self.clock())
        try:
            answer, ms = self.fetch(url)
        except _Failed as e:
            self.month_failed(key, miss, str(e))
            return
        except _NoAnswer:
            self.month_failed(key, miss, "no answer")
            raise
        if _redirected(url, answer):
            self.record(url, answer, ms, "redirect", _location(answer))
            self.month_failed(key, miss, "redirect")
            return
        page = (
            answer.body.decode("utf-8", errors="replace")
            if answer.status == 200
            else ""
        )
        slugs, self.res.undated = (
            pages_mod.event_slugs(page),
            pages_mod.undated_slugs(page),
        )
        if slugs:
            self.listed(key, url, answer, ms, slugs)
        else:
            self.unlisted(key, url, answer, ms, miss, warm)

    def unlisted(
        self,
        key: str,
        url: str,
        answer: net.Answer,
        ms: int,
        miss: trickle.Owed,
        warm: bool,
    ) -> None:
        """Count a month's index that listed no events."""
        y, m = int(key[:4]), int(key[5:7])
        outcome = "missing" if answer.status == 404 else "empty"
        self.record(url, answer, ms, outcome)
        if (
            answer.status == 200
            and (self.clock().date() - date(y, m, 1)).days < NEW_MONTH_DAYS
        ):
            self.months[key] = {"read": trickle.stamp(self.clock()), "events": 0}
            self.res.index_outcome = "no events yet"
            return
        self.month_failed(key, miss, outcome)
        if answer.status == 404 or (warm and self.canary_whole(None)):
            seen = self.months[key]
            seen["miss"]["tries"] += 1
            seen["empty_days"] = sorted(
                {*seen.get("empty_days", ()), self.clock().date().isoformat()}
            )

    def listed(
        self, key: str, url: str, answer: net.Answer, ms: int, slugs: list[str]
    ) -> None:
        """Keep a month's index read whole; owe each event it lists not yet stored."""
        self.record(url, answer, ms, "whole", f"{len(slugs)} events")
        at = self.clock()
        self.months[key] = {"read": trickle.stamp(at), "events": len(slugs)}
        if self.res.undated:
            self.months[key]["undated"] = self.res.undated
        self.res.listed = len(slugs)
        for slug in slugs:
            parsed = pages_mod.parse_slug(slug)
            if parsed and slug not in self.owed and not storage_mod.is_stored(slug):
                self.owed[slug] = trickle.Owed(day=parsed[1], found=trickle.stamp(at))
                self.res.newly_owed += 1
        self.res.index_outcome = (
            f"{len(slugs)} events, {self.res.newly_owed} newly owed"
        )

    def month_failed(self, key: str, miss: trickle.Owed, outcome: str) -> None:
        """Count a failed try at a month's index.

        The try is kept with whatever the index was read as before.
        """
        at = self.clock()
        miss.tried(at, outcome, miss=False)
        self.months[key] = {**self.months.get(key, {}), "miss": asdict(miss)}
        self.res.index_outcome = f"{outcome}; {next_try(at, miss.retry_at())}"

    def event(self, slug: str) -> None:
        """Ask for one owed event: stored and paid off, or tried and still owed."""
        owed, url = self.owed[slug], f"{pages_mod.BASE}/decklist/{slug}"
        warm = owed.ready(self.clock())
        try:
            answer, ms = self.fetch(url)
        except _Failed as e:
            owed.tried(self.clock(), str(e), miss=False)
            self.missed(slug, str(e))
            return
        except _NoAnswer:
            owed.tried(self.clock(), "no answer", miss=False)
            raise
        if answer.status == 404 or _redirected(url, answer):
            outcome = "missing" if answer.status == 404 else "redirect"
            self.record(
                url,
                answer,
                ms,
                outcome,
                "" if outcome == "missing" else _location(answer),
            )
            owed.tried(self.clock(), outcome, miss=True)
            self.missed(slug, outcome)
            return
        data = _decklists(answer.body)
        if data is not None:
            self.keep(slug, url, answer, ms, data, warm)
            return
        self.record(url, answer, ms, "empty")
        if (self.clock().date() - date.fromisoformat(owed.day)).days < PENDING_DAYS:
            owed.tried(self.clock(), "not published yet", miss=False)
            self.res.pending.append(slug)
            return
        owed.tried(self.clock(), "empty", miss=False)
        self.missed(slug, "empty")
        if warm and self.canary_whole(slug):
            owed.tries += 1

    def keep(
        self,
        slug: str,
        url: str,
        answer: net.Answer,
        ms: int,
        data: dict[str, Any],
        warm: bool,
    ) -> None:
        """Store an event fetched with its lists, parsed and as served; pay it off."""
        try:
            event = pages_mod.parse_event(slug, data)
        except (ValueError, KeyError, TypeError, AttributeError) as e:
            self.record(url, answer, ms, "unparseable", str(e))
            self.owed[slug].tried(self.clock(), "unparseable", miss=False)
            self.res.broken.append((slug, str(e) or type(e).__name__))
            return
        self.record(url, answer, ms, "whole", f"{len(event.decks)} decks")
        storage_mod.save(event)
        storage_mod.save_raw(slug, data, url, self.clock(), answer.body)
        del self.owed[slug]
        self.res.fetched.append(event)
        self.res.retried += warm
        _learn(self.ages, slug, self.clock())

    def missed(self, slug: str, outcome: str) -> None:
        """Note an owed event still owed after this run's try."""
        owed = self.owed[slug]
        self.res.missed.append(
            (slug, outcome, None if owed.warm() else owed.retry_at())
        )


def _carry_misses(owed: dict[str, trickle.Owed], at: datetime) -> int:
    """Carry the old misses file's events into the owed list, their counts as tries.

    A misses file that can't be read is set aside (trickle.set_aside_damaged), and
    carries none.

    Returns:
        How many events were carried.
    """
    path = misses_path()
    if not path.exists():
        return 0
    try:
        misses = files.read_json(path, {})
    except Unreadable as e:
        trickle.set_aside_damaged(path, e.why)
        return 0
    carried = 0
    for slug, count in misses.items() if isinstance(misses, dict) else ():
        parsed = pages_mod.parse_slug(slug)
        if parsed is not None and not storage_mod.is_stored(slug):
            entry = owed.setdefault(
                slug, trickle.Owed(day=parsed[1], found=trickle.stamp(at))
            )
            entry.tries = max(entry.tries, count if isinstance(count, int) else 0)
            entry.last = entry.last or "empty"
            carried += 1
    trickle.save_owed(SOURCE, owed)
    path.unlink()
    return carried


def _set_aside_undated(owed: dict[str, trickle.Owed], at: datetime) -> list[str]:
    """Move the owed pages whose name isn't an event's to the set-aside file.

    They are kept there, and never asked for. Each is written there before it leaves the
    list.

    Returns:
        The pages set aside.
    """
    gone = [slug for slug in owed if pages_mod.parse_slug(slug) is None]
    for slug in gone:
        trickle.set_aside(SOURCE, slug, owed[slug], "its name holds no real date", at)
        del owed[slug]
    return gone


def _months(saved: dict[str, Any]) -> dict[str, Month]:
    """Return the months a saved file holds.

    Raises:
        Unreadable: A month is not a table.
    """
    if not all(isinstance(seen, dict) for seen in saved.values()):
        raise Unreadable(months_path(), "holds a month that is not a table")
    return saved


def _read_months() -> dict[str, Month]:
    """Read each month's index as kept; none when there is no file or it is damaged."""
    return trickle.read_state(months_path(), _months, dict)


def _save_months(months: dict[str, Month]) -> None:
    trickle.write_state(months_path(), months)


def run_trickle(
    get: Callable[[str], net.Answer] = _get,
    clock: Callable[[], datetime] = times.now,
    sleep: Callable[[float], None] = time.sleep,
    tracker: Tracker = SILENT,
) -> TrickleResult:
    """Run once, as the job does every 10 minutes.

    Paused, it asks for nothing; otherwise at most one index page, then owed events that
    are due (see due), as many as the pace allows. While the sweep back through the
    indexes goes on, the events never asked for are taken newest and oldest in turn,
    each run starting from the other end. State found damaged is set aside and starts
    fresh (riffle.trickle).
    """
    with _lock() as held:
        if not held:
            return TrickleResult(busy=True)
        at = clock()
        owed = trickle.load_owed(SOURCE)
        res = TrickleResult(
            set_aside=_set_aside_undated(owed, at), carried=_carry_misses(owed, at)
        )
        res.moved = storage_mod._file_events()
        log = trickle.RequestLog(SOURCE)
        pace, months, ages = trickle.load_pace(SOURCE), _read_months(), _read_ages(log)
        res.forgotten = _forget_empty(months)
        start = pace.oldest_first if not _sweep(months, at)[1] else None
        run = _Trickle(
            get, clock, sleep, log, pace, owed, months, ages, res, start, _read_rules()
        )
        try:
            res.paused_until = pace.paused(at)
            if res.paused_until is not None:
                res.why = pace.why
            else:
                res.budget = pace.budget(log, at)
                run.room = trickle.CEILING - log.count(at - trickle.WINDOW)
                _pages(run, tracker)
                pace.oldest_first = not pace.oldest_first
                if run.asked and not run.failed:
                    res.raised = pace.all_whole()
        finally:
            trickle.save_owed(SOURCE, owed)
            trickle.save_pace(SOURCE, pace)
            _save_months(months)
            trickle.write_state(ages_path(), ages)
            _tally(res, pace, owed, ages, clock(), tracker)
        return res


def _tally(
    res: TrickleResult,
    pace: trickle.Pace,
    owed: dict[str, trickle.Owed],
    ages: dict[str, float],
    at: datetime,
    tracker: Tracker,
) -> None:
    """Count what is owed after a run.

    A step fails for owed events that can't say when they're due.
    """
    undue: list[tuple[str, Exception]] = []
    res.level, res.owed, res.due = (
        pace.level,
        len(owed),
        len(due(owed, at, undue, ages)),
    )
    res.waiting = waiting(owed, ages, at)
    res.undue = res.undue or undue
    if res.undue:
        tracker.step("mtgo owed list").fail(
            f"{len(res.undue)} owed events can't say when they're due"
        )


def _pages(run: _Trickle, tracker: Tracker) -> None:
    """Send the run's requests, as progress steps.

    A throttle, a missing answer, or a canary that fails defers the rest to the next
    run; only lists that won't parse fail a step.
    """
    res, left = run.res, run.res.budget
    step = None
    try:
        if left and (ym := next_index(run.months, run.clock())) is not None:
            step = tracker.step(f"mtgo.com index {_key(*ym)}")
            run.index(*ym)
            step.ok(res.index_outcome)
            left -= 1
        todo = due(run.owed, run.clock(), res.undue, run.ages, run.oldest_first)[:left]
        if todo:
            step = tracker.step("mtgo events", total=len(todo), unit="events")
            for n, slug in enumerate(todo, 1):
                run.event(slug)
                step.update(n)
            retried = f" ({res.retried} on a retry)" if res.retried else ""
            pending, missed = len(res.pending), len(res.missed)
            outcome = (
                f"{len(res.fetched)} new{retried}, {pending} not published yet, "
                f"{missed} missed"
            )
            if res.broken:
                step.fail(f"{outcome}, {len(res.broken)} unreadable")
            else:
                step.ok(outcome)
    except _Stop as e:
        if res.throttled is None:
            res.stopped = str(e)
        if step is not None:
            step.ok(f"deferred: {e}")


def forget(slug: str) -> bool:
    """Drop one event from the owed list by hand.

    Returns:
        Whether it was owed.

    Raises:
        RuntimeError: A trickle run holds the owed list.
    """
    with _lock() as held:
        if not held:
            raise RuntimeError("a trickle run is in progress; try again in a minute")
        owed = trickle.load_owed(SOURCE)
        if owed.pop(slug, None) is None:
            return False
        trickle.save_owed(SOURCE, owed)
        return True


@dataclass
class TrickleStatus:
    """The trickle's state, as `riffle mtgo status` shows it."""

    at: datetime
    pace: trickle.Pace
    paused_until: datetime | None
    window: list[trickle.Request]
    """The requests in the last trickle.WINDOW."""
    day: list[trickle.Request]
    """The requests in the last 24 hours."""
    owed: dict[str, trickle.Owed]
    months: dict[str, Month]
    sweep_done: bool
    ages: dict[str, float] = field(default_factory=dict)
    """By kind, in hours: see ages_path."""
    waiting: int = 0
    """Owed events too young to ask for."""


def status(clock: Callable[[], datetime] = times.now) -> TrickleStatus:
    """Read the trickle's state as it stands."""
    at = clock()
    pace, log, owed, months = (
        trickle.load_pace(SOURCE),
        trickle.RequestLog(SOURCE),
        trickle.load_owed(SOURCE),
        _read_months(),
    )
    ages = _read_ages(log)
    day = log.since(at - timedelta(days=1))
    window = [r for r in day if times.parse(r.at) >= at - trickle.WINDOW]
    done = bool(months) and _sweep(months, at)[1]
    return TrickleStatus(
        at,
        pace,
        pace.paused(at),
        window,
        day,
        owed,
        months,
        done,
        ages,
        waiting(owed, ages, at),
    )


def _when(miss: trickle.Owed, seen: Month, at: datetime) -> str:
    """Say when a month whose index failed is asked again."""
    if _settled(seen):
        return "not asked again"
    try:
        return next_try(at, miss.retry_at())
    except ValueError:
        return "can't say when it's due"


def unread_months(
    months: dict[str, Month], at: datetime
) -> list[tuple[str, trickle.Owed, int, str]]:
    """List the months whose index failed and isn't read whole yet, newest first.

    Returns:
        For each: the month, its tries, the days it was believed empty, and when it's
        asked again.
    """
    out = []
    for key in sorted(months, reverse=True):
        seen = months[key]
        miss = _miss(seen)
        if miss is not None and not _whole(seen):
            out.append(
                (key, miss, len(seen.get("empty_days") or ()), _when(miss, seen, at))
            )
    return out
