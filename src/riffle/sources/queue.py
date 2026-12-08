"""What a queue source owes, and when each owed item is asked again.

Nothing leaves the owed list except by being kept, or by a person setting it aside. An
item never asked for is due at once. One that fails is asked again at each of the next
runs until its round of tries is over; then it waits, an hour at first and twice as long
after each further round, up to a day while the item is young and a week once it is old.
"""

from collections.abc import Callable
from dataclasses import dataclass
from datetime import date, datetime, timedelta
from typing import Any

ROUND = 3
READY = timedelta(hours=1)
FRESH_DAYS = 30
RETRY_FIRST = timedelta(hours=1)
RETRY_FRESH = timedelta(days=1)
RETRY_OLD = timedelta(days=7)


@dataclass
class Owed:
    """One item owed: when it was found, and how its tries have gone."""

    day: date
    """The item's own date, by the source's clock."""
    found: datetime
    asks: int = 0
    """Every try, whatever it came to."""
    misses: int = 0
    """Tries the source answered by saying the item is not there."""
    last_try: datetime | None = None
    last: str = ""
    """What the last try came to."""
    again: int = 0
    """Tries left in its round, one at each of the next runs."""
    rounds: int = 0
    """Rounds over so far: how long the next wait is."""

    def warm(self) -> bool:
        """Say whether a round is under way.

        A round is under way when the last try failed and the next run asks again.
        """
        return self.again > 0

    def ready(self, now: datetime) -> bool:
        """Say whether a page its last try started building is ready now.

        A source that builds a page when it is first asked serves it whole for about an
        hour after. A round whose next run came later than that starts cold.
        """
        return self.warm() and self.last_try is not None and now - self.last_try < READY

    def retry_at(self) -> datetime | None:
        """Return when it is due again; None if never asked, and so due now."""
        if self.last_try is None:
            return None
        if self.warm():
            return self.last_try
        if (self.last_try.date() - self.day).days > FRESH_DAYS:
            return self.last_try + RETRY_OLD
        return self.last_try + min(
            RETRY_FIRST * (1 << min(max(self.rounds, 1) - 1, 10)), RETRY_FRESH
        )

    def due(self, now: datetime) -> bool:
        """Say whether it is due a try."""
        retry = self.retry_at()
        return retry is None or now >= retry

    def tried(self, now: datetime, outcome: str, miss: bool = False) -> None:
        """Record a failed try: it starts a round or goes on with the one under way."""
        self.last_try, self.last = now, outcome
        self.asks += 1
        self.misses += miss
        self.again = self.again - 1 if self.again else ROUND - 1
        if not self.again:
            self.rounds += 1


def in_turn(keys: list[str], oldest_first: bool) -> list[str]:
    """Take keys given newest first from each end in turn, starting at the end named."""
    out, low, high, old = [], 0, len(keys) - 1, oldest_first
    while low <= high:
        if old:
            out.append(keys[high])
            high -= 1
        else:
            out.append(keys[low])
            low += 1
        old = not old
    return out


def order(
    owed: dict[str, Owed],
    now: datetime,
    oldest_first: bool | None = None,
    rank: Callable[[str], Any] = str,
) -> list[str]:
    """Return the keys due a try, in the order a run asks them.

    First those whose page is ready, newest first; then those never asked, newest first,
    or newest and oldest in turn when ``oldest_first`` is not None; then retries whose
    round is over, newest first, so one that keeps failing cannot hold up the rest.
    Items of one day are ordered by ``rank``.
    """
    ready: list[str] = []
    never: list[str] = []
    cold: list[str] = []
    for key, item in owed.items():
        if item.due(now):
            (
                never if item.last_try is None else ready if item.ready(now) else cold
            ).append(key)

    def newest(keys: list[str]) -> list[str]:
        return sorted(keys, key=lambda key: (owed[key].day, rank(key)), reverse=True)

    never = newest(never)
    if oldest_first is not None:
        never = in_turn(never, oldest_first)
    return newest(ready) + never + newest(cold)
