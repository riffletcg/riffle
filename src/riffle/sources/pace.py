"""How hard a source may be asked, decided in one place for every provider.

A source's limits are data a person maintains: how many requests in any window, the gap
between two requests, how long to pause when the source asks for a pause without naming
one, how long to back off after a failure, and a budget of requests a UTC day. This
module holds the state those limits act on (``Pace`` and ``Budget``) and the one
question a collect loop asks before every request: ``allow``.

A pause is never slept through. It becomes a not-before time that is kept on disk, so a
run that starts five minutes later, or after a restart, still honours it.
"""

from collections.abc import Mapping
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, time, timedelta

from riffle.common import times

DAY = timedelta(days=1)


@dataclass(frozen=True)
class Limits:
    """One source's limits, as its definition declares them."""

    requests: int
    """At most this many requests in any window."""
    window: timedelta
    gap: timedelta = timedelta(0)
    """The least time between two requests."""
    pauses: tuple[timedelta, ...] = (timedelta(hours=1),)
    """How long to pause when throttled without a named wait; one step longer each time
    it happens again within ``recent``."""
    recent: timedelta = DAY
    backoff: timedelta = timedelta(minutes=5)
    """How long to wait after a failure, doubling with each in a row, up to the cap."""
    backoff_cap: timedelta = DAY
    daily: int | None = None
    """The most requests in a UTC day, when the source has a budget."""
    order: tuple[str, ...] = ()
    """The kinds of request the budget serves, most important first."""
    levels: int = 0
    """For a queue source, the most items a run may ask; it starts at one and learns."""


@dataclass
class Pace:
    """What a source's limits act on: requests lately sent and any pause in force."""

    recent: list[datetime] = field(default_factory=list)
    paused_until: datetime | None = None
    why: str = ""
    last_throttle: datetime | None = None
    pause_step: int = 0
    failures: int = 0
    level: int = 1

    def sent(self, at: datetime, limits: Limits) -> None:
        """Count one request, and forget those older than any window can reach."""
        self.recent = [t for t in self.recent if at - t < limits.window] + [at]

    def in_window(self, now: datetime, limits: Limits) -> int:
        """Return how many requests the window ending now holds."""
        return sum(1 for t in self.recent if now - t < limits.window)

    def room(self, now: datetime, limits: Limits) -> int:
        """Return how many items a queue run may ask: its level, cut to the window."""
        return max(0, min(self.level, limits.requests - self.in_window(now, limits)))

    def throttled(
        self, now: datetime, limits: Limits, why: str, until: datetime | None
    ) -> datetime:
        """Pause as long as the source asked, else by the next of the limits' pauses.

        Returns:
            When the pause ends.
        """
        again = (
            self.last_throttle is not None and now - self.last_throttle <= limits.recent
        )
        self.pause_step = (
            min(self.pause_step + 1, len(limits.pauses) - 1) if again else 0
        )
        self.paused_until = (
            until if until is not None else now + limits.pauses[self.pause_step]
        )
        self.last_throttle, self.why = now, why
        self.level = max(1, self.level - 1)
        return self.paused_until

    def failed(self, now: datetime, limits: Limits, why: str) -> datetime:
        """Back off after a failure, twice as long as after the one before it."""
        self.failures += 1
        wait = min(limits.backoff * 2 ** min(self.failures - 1, 20), limits.backoff_cap)
        self.paused_until, self.why = now + wait, why
        return self.paused_until

    def answered(self) -> None:
        """An answer came: the next failure starts the backoff again."""
        self.failures = 0

    def run_ended(self, all_whole: bool, limits: Limits) -> None:
        """A queue run whose every answer was whole may ask one more item next time."""
        if all_whole and self.level < max(1, limits.levels):
            self.level += 1


@dataclass
class Budget:
    """Requests sent each UTC day, by kind. Only the last few days are kept."""

    days: dict[date, dict[str, int]] = field(default_factory=dict)
    KEPT = 14

    def count(self, at: datetime, kind: str) -> None:
        """Count one request under its UTC day."""
        day = at.astimezone(UTC).date()
        kinds = self.days.setdefault(day, {})
        kinds[kind] = kinds.get(kind, 0) + 1
        for old in sorted(self.days)[: -self.KEPT]:
            del self.days[old]

    def spent(self, day: date) -> int:
        """Return every request counted on a UTC day."""
        return sum(self.days.get(day, {}).values())


@dataclass(frozen=True)
class Verdict:
    """Whether a request may go now; if not, when to ask again and why."""

    ok: bool
    until: datetime | None = None
    why: str = ""
    spacing: bool = False
    """Whether the wait is only the space the limits keep between requests, which a run
    sits out; a pause, a not-before time, and a spent budget end its asking instead."""


def allow(
    limits: Limits,
    pace: Pace,
    budget: Budget,
    not_before: Mapping[str, datetime],
    feed: str,
    now: datetime,
    kind: str = "",
    ahead: int = 0,
) -> Verdict:
    """Decide whether one request for a feed may go now.

    Args:
        limits: The source's limits.
        pace: The source's pace.
        budget: The source's request counts.
        not_before: Each feed's not-before time, where the source set one.
        feed: The feed the request is for.
        now: The time, in UTC.
        kind: What the request counts as in the daily budget.
        ahead: Requests of more important kinds still to come today, which this one must
            leave room for.
    """
    if pace.paused_until is not None and pace.paused_until > now:
        return Verdict(False, pace.paused_until, f"paused: {pace.why}")
    waits = not_before.get(feed)
    if waits is not None and waits > now:
        return Verdict(False, waits, "the source asked not to be asked before then")
    if limits.daily is not None:
        today = now.astimezone(UTC).date()
        tomorrow = datetime.combine(today + DAY, time(), UTC)
        spent = budget.spent(today)
        if spent >= limits.daily:
            return Verdict(
                False,
                tomorrow,
                f"the day's budget of {limits.daily:,} requests is spent",
            )
        first = not limits.order or kind == limits.order[0]
        if not first and spent + ahead >= limits.daily:
            return Verdict(
                False,
                tomorrow,
                "what is left of the day's budget is kept for what comes first",
            )
    if pace.in_window(now, limits) >= limits.requests:
        oldest = min(t for t in pace.recent if now - t < limits.window)
        return Verdict(
            False,
            oldest + limits.window,
            "the window holds as many requests as allowed",
            True,
        )
    if pace.recent and now - max(pace.recent) < limits.gap:
        return Verdict(
            False,
            max(pace.recent) + limits.gap,
            "too soon after the last request",
            True,
        )
    return Verdict(True)


def not_before(retry_after: str | None, now: datetime) -> datetime | None:
    """Read a Retry-After header, in seconds or as an HTTP date, as a not-before time.

    Returns:
        The time, or None when there is no header, it is neither form, it names no zone,
        or it asks for no wait.
    """
    if retry_after is None:
        return None
    text = retry_after.strip()
    if text.isascii() and text.isdigit():
        try:
            until = now + timedelta(seconds=int(text))
        except OverflowError:
            return None
    else:
        named = times.http_date(text)
        if named is None:
            return None
        until = named
    return until if until > now else None
