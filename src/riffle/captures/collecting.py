"""The collect loop: ask one source's provider what is new, and record whatever comes.

A run takes the source's lock, reads its state and what the store holds, and then asks.
Before every request the source's pace is asked whether it may go, and robots.txt
whether the address may be asked. The few seconds the limits keep between two requests
are waited out. Anything longer is not: a pause the source asked for, a back-off after a
failure, and a day's spent budget are written to the source's state directory, the feed
waits for a later run, and that run, or the next after a restart, still honours them.
After every exchange the state is changed by its outcome and written back, the capture
is written when there is one, and an attempt line is written whatever happened.

A feed source is asked feed by feed, in the order its provider lists them; the list is
read again whenever a kept feed is one that others read, since it names them. For a
source each of whose whole readings replaces the one before, a run that kept a whole
reading of a paged feed then has the store delete the older ones. A queue source reads
at most one index page and then asks as many owed items as its pace allows.
"""

import time
from collections import Counter, deque
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any, cast
from urllib.parse import urlsplit

import riffle.sources as sources
from riffle.captures.log import Attempt
from riffle.captures.reading import View
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files, times
from riffle.common.errors import RiffleError, Unreadable
from riffle.sources import cadence, outcomes, pace, robots
from riffle.sources import state as states
from riffle.sources.contract import (
    KEEPS,
    Feed,
    Fetched,
    Outcome,
    Provider,
    QueueProvider,
    Rereads,
)
from riffle.sources.definition import Definition
from riffle.sources.http import Client
from riffle.sources.robots import Rule, Rules

ROBOTS = "robots.json"
ROBOTS_FEED = "robots/"
"""A host's robots.txt is kept under this and the host's name."""
ABSENT = tuple(range(400, 500))
"""A host that answers any client error for its robots.txt has none."""
INDEX = "the index"
"""What a queue source's skipped index page is listed as.

Which page it is is the provider's to say."""


class Held(RiffleError):
    """The source's definition holds it: no collector may ask it yet."""


@dataclass(frozen=True)
class Skipped:
    """A feed not asked, and why; when it may be asked again, where that is known."""

    feed: str
    why: str
    until: datetime | None = None


@dataclass
class Collected:
    """What one run did."""

    source: str
    attempts: list[Attempt] = field(default_factory=list)
    skipped: list[Skipped] = field(default_factory=list)
    notices: list[str] = field(default_factory=list)
    """What a person should look at.

    That is a refusal by robots.txt, a run of empty answers, or a mended file."""

    @property
    def kept(self) -> list[Attempt]:
        """Return the attempts that kept new content."""
        return [attempt for attempt in self.attempts if attempt.outcome == Outcome.LIST]

    @property
    def failed(self) -> list[Attempt]:
        """Return the attempts that failed."""
        return [attempt for attempt in self.attempts if attempt.failed]


def _rules_table(rules: Rules) -> dict[str, Any]:
    return {
        "fetched": times.stamp(rules.fetched),
        "closed": rules.closed,
        "groups": [
            [list(agents), [[rule.allow, rule.path] for rule in group]]
            for agents, group in rules.groups
        ],
    }


def _read_rules(table: dict[str, Any]) -> Rules:
    groups = tuple(
        (tuple(agents), tuple(Rule(bool(allow), str(path)) for allow, path in group))
        for agents, group in table["groups"]
    )
    return Rules(times.parse(table["fetched"]), groups, str(table["closed"]))


class _Run:
    """One run over a source: its state, its view of the store, and what it has done."""

    def __init__(
        self,
        definition: Definition,
        writer: Writer,
        client: Client,
        clock: Callable[[], datetime],
        sleep: Callable[[float], None],
        every: timedelta | None,
        exceptions: Sequence[str],
    ) -> None:
        self.definition = definition
        self.limits = definition.limits
        self.writer = writer
        self.client = client
        self.clock = clock
        self.sleep = sleep
        self.every = every
        self.exceptions = tuple(exceptions)
        self.folder = writer.layout.state(definition.name)
        self.done = Collected(definition.name)
        self._files = {
            name: held
            for name in (*states.FILES, ROBOTS)
            if (held := files.read_json(self.folder / name)) is not None
        }
        self.state = states.load(self._files, writer.index.digests())
        self.rules = self._load_rules()
        self.view = View(writer.store, writer.index, writer.layout.root)
        self.provider = sources.provider(
            definition, client, self.state, self.view, clock
        )
        self.mark = len(client.sent)
        client.permit = self.permit

    def _load_rules(self) -> dict[str, Rules]:
        held = self._files.get(ROBOTS, {"version": states.VERSION, "data": {}})
        try:
            if held["version"] != states.VERSION:
                raise ValueError(f"version {held['version']!r}")
            return {host: _read_rules(table) for host, table in held["data"].items()}
        except (KeyError, TypeError, ValueError) as e:
            raise Unreadable(
                self.folder / ROBOTS, f"does not hold what it should ({e!r})"
            ) from e

    def save(self) -> None:
        """Write each state file whose content changed since it was read or written."""
        wanted = states.dump(self.state)
        rules = {host: _rules_table(rules) for host, rules in self.rules.items()}
        wanted[ROBOTS] = {"version": states.VERSION, "data": rules}
        for name, content in wanted.items():
            if self._files.get(name) != content:
                files.write_json(self.folder / name, content)
                self._files[name] = content

    def _sent(self) -> list[Any]:
        """Return the requests that went out since the last time this was asked."""
        sent = self.client.sent[self.mark :]
        self.mark = len(self.client.sent)
        return sent

    def _noted(self, attempt: Attempt) -> None:
        self.done.attempts.append(attempt)
        self.view.noted(attempt)
        self.save()

    def record(
        self,
        feed: str,
        fetched: Fetched,
        started: datetime,
        kind: str = "",
        due: datetime | None = None,
    ) -> Attempt:
        """Change the state by an exchange and write its capture and attempt line.

        Then save the state.
        """
        self.state.record(feed, fetched, self._sent(), self.limits, started, kind)
        attempt = self.writer.exchange(
            feed, fetched, started, self.clock(), due
        ).attempt
        self._noted(attempt)
        return attempt

    def permit(self, url: str) -> str:
        """Say why robots.txt keeps a request from going, or nothing when it may go.

        A host's robots.txt is read first when it has not been read within a day, and
        the request it was read for then waits its turn like any other.
        """
        parts = urlsplit(url)
        if parts.path == "/robots.txt":
            return ""
        host = parts.netloc
        rules = self.rules.get(host)
        if rules is None or rules.stale(self.clock()):
            rules = self._read_robots(url, host)
            if not rules.closed and self._wait(ROBOTS_FEED + host, note=False) is None:
                rules = Rules(rules.fetched, closed="the source is paused")
        if robots.allowed(url, rules) or url.startswith(self.exceptions):
            return ""
        why = f"the robots.txt of {host} disallows it"
        if rules.closed:
            why = f"the robots.txt of {host} could not be read ({rules.closed})"
        notice = f"{url} was not asked: {why}"
        if notice not in self.done.notices:
            self.done.notices.append(notice)
        return why

    def _read_robots(self, url: str, host: str) -> Rules:
        """Fetch a host's robots.txt, keep it like any feed, and return its rules."""
        feed = Feed(
            ROBOTS_FEED + host,
            robots.address(url),
            "text/plain",
            robots.MAX_BYTES,
            absent=ABSENT,
        )
        now = self._wait(feed.name, note=False)
        if now is None:
            return Rules(self.clock(), closed="the source is paused")
        exchange = self.client.ask(
            feed.url, accept=feed.accept, max_bytes=feed.max_bytes
        )
        last = self.state.digests.get(feed.name)
        fetched = outcomes.settle(
            exchange, feed, now, lambda answered: outcomes.Reading(), last
        )
        attempt = self.record(feed.name, fetched, now)
        # A host without a robots.txt has no rules; that is not a run of empty answers.
        self.state.empties.pop(feed.name, None)
        rules = robots.read(exchange, now)
        if attempt.outcome == Outcome.THROTTLED:
            rules = Rules(now, closed="the host asked for a pause")
        # A file that could not be read is asked for again by the next run, not in a
        # day.
        if not rules.closed:
            self.rules[host] = rules
            self.save()
        return rules

    def _wait(
        self, feed: str, kind: str = "", ahead: int = 0, note: bool = True
    ) -> datetime | None:
        """Wait out the limits' gap between requests, and return when a request may go.

        Returns:
            The time, or None when a pause, a not-before time, or the day's budget keeps
            the request from going in this run; the feed is then noted as skipped.
        """
        waited = None
        while True:
            now = self.clock()
            verdict = pace.allow(
                self.limits,
                self.state.pace,
                self.state.budget,
                self.state.not_before,
                feed,
                now,
                kind,
                ahead,
            )
            if verdict.ok:
                return now
            # A clock that a wait does not move would wait forever.
            if not verdict.spacing or verdict.until is None or now == waited:
                if note:
                    self.done.skipped.append(Skipped(feed, verdict.why, verdict.until))
                return None
            self.sleep((verdict.until - now).total_seconds())
            waited = now

    def ask(self, provider: Provider, feed: Feed, ahead: int) -> bool:
        """Ask a feed if it is due and allowed; say whether new content was kept."""
        due = None
        if self.every is not None:
            now = self.clock()
            checks = self.view.checks(feed.name, now)
            plan = cadence.next_due(self.view.made(feed.name), checks, now, self.every)
            if not plan.ask:
                self.done.skipped.append(Skipped(feed.name, "not due yet", plan.next))
                return False
            due = plan.due
        started = self._wait(feed.name, feed.kind, ahead)
        if started is None:
            return False
        check = provider.check(feed)
        if check.fetched is not None:
            self.record(feed.name, check.fetched, started, feed.kind, due)
            return False
        sent = self._sent()
        if check.new:
            if sent:
                # The check asked the source, so the fetch waits its turn after it.
                self.state.count(sent, self.limits, feed.kind)
                started = self._wait(feed.name, feed.kind, ahead)
                if started is None:
                    return False
            fetched = provider.fetch(feed)
            return (
                self.record(feed.name, fetched, started, feed.kind, due).outcome
                == Outcome.LIST
            )
        if not sent:
            self.done.skipped.append(Skipped(feed.name, check.why))
            return False
        # The check cost a request, and its answer said there is nothing new to fetch.
        self.state.count(sent, self.limits, feed.kind)
        attempt = Attempt(
            source=self.definition.name,
            feed=feed.name,
            started=started,
            finished=self.clock(),
            outcome=Outcome.NOT_MODIFIED.value,
            capturer=self.writer.capturer,
            status=sent[-1].status,
            due=due,
            url=feed.url,
            detail=f"checked, not fetched: {check.why}",
        )
        self.writer.attempt(attempt)
        self._noted(attempt)
        return False

    def feeds(self, provider: Provider) -> None:
        """Ask each feed the provider lists, rereading as kept feeds name more."""
        handled: set[str] = set()
        pending: deque[Feed] = deque()
        waiting: Counter[str] = Counter()
        order = self.limits.order

        def relist() -> None:
            pending.clear()
            pending.extend(
                feed for feed in provider.feeds() if feed.name not in handled
            )
            waiting.clear()
            waiting.update(feed.kind for feed in pending)

        relist()
        while pending:
            feed = pending.popleft()
            waiting[feed.kind] -= 1
            handled.add(feed.name)
            ahead = (
                sum(waiting[kind] for kind in order[: order.index(feed.kind)])
                if feed.kind in order
                else 0
            )
            kept = self.ask(provider, feed, ahead)
            if not pending or (
                kept and any(later.needs == feed.name for later in pending)
            ):
                relist()

    def queue(self, provider: QueueProvider) -> None:
        """Read the index page that is due, then ask the owed items the pace allows."""
        now = self._wait(INDEX)
        if now is None:
            return
        found = provider.discover()
        if found is not None:
            self.record(found.feed, found.fetched, now)
        asked = whole = 0
        for item in provider.owed():
            now = self._wait(item.name)
            if now is not None:
                attempt = self.record(item.name, provider.fetch(item), now)
                asked += 1
                whole += attempt.outcome in KEEPS
        self.state.pace.run_ended(asked > 0 and whole == asked, self.limits)

    def prune(self, provider: Rereads) -> None:
        """Prune what each whole reading kept in this run replaces.

        A reading is whole when every page its kept pages name was kept in this run, and
        the last of them says no page follows. A feed this run read only in part keeps
        the reading before it, and the run says so.
        """
        kept = {
            attempt.feed: attempt.started
            for attempt in self.done.attempts
            if attempt.outcome in KEEPS
        }
        for pages in provider.readings():
            first = pages.feeds[0]
            if pages.ends and kept.keys() >= set(pages.feeds):
                self.writer.prune(first, kept[first])
            else:
                self.done.notices.append(
                    f"{first} was not read to its last page in this run, so the "
                    "reading before it is kept"
                )

    def run(self) -> Collected:
        """Ask the source what the pace allows, and say what was done.

        The state is saved whatever happens.
        """
        try:
            if hasattr(self.provider, "discover"):
                self.queue(cast(QueueProvider, self.provider))
            else:
                self.feeds(self.provider)
            if hasattr(self.provider, "readings"):
                self.prune(cast(Rereads, self.provider))
        finally:
            self.save()
        for feed, empties in self.state.empties.items():
            if empties.warns:
                self.done.notices.append(
                    f"{feed} has held nothing {empties.runs:,} times in a row since "
                    f"{times.stamp(empties.first)}: {empties.what}"
                )
        self.done.notices += self.writer.notes
        return self.done


def collect(
    definition: Definition,
    *,
    root: Path | None = None,
    client: Client | None = None,
    clock: Callable[[], datetime] = times.now,
    sleep: Callable[[float], None] = time.sleep,
    every: timedelta | None = None,
    exceptions: Sequence[str] = (),
) -> Collected:
    """Run one source's collect loop once.

    Args:
        definition: The source, as its definition describes it.
        root: The data directory; the one in use when not given.
        client: The client to ask through; one for the definition's hosts when not
            given.
        clock: The clock.
        sleep: Waits so many seconds; the clock given must move by as much.
        every: How often the run is started. With it, a feed is asked only when its
            learned cadence says it is due; without it, every feed is asked.
        exceptions: Address prefixes that may be asked although robots.txt disallows
            them, because a person has recorded a decision that they may.

    Raises:
        Held: The source's definition holds it, so nothing is asked.
        Locked: Another run is collecting this source.
        Unreadable: The source's state or index cannot be read. Nothing is reset.
    """
    if definition.held:
        raise Held(
            f"{definition.name} is held, so nothing was asked: {definition.held}"
        )
    layout = files.layout(root)
    asks = client or Client(definition.hosts, clock=clock)
    try:
        with Writer(layout, definition.name, definition.store, COLLECTOR) as writer:
            return _Run(definition, writer, asks, clock, sleep, every, exceptions).run()
    finally:
        if client is None:
            asks.close()
