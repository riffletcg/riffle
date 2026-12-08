"""Slow, steady fetching from a source that throttles, without giving anything up.

Three parts, each kept in the data folder under the source's name:

- the request log (<source>-requests.jsonl): every request, one line each, so how
  hard the source was asked, and how it answered, can always be read back;
- the pace (<source>-pace.json): pages a run, at one of LEVELS. A run whose every
  answer was whole raises it one; only a pause, when the source asks for one, drops
  it. Whatever the level, no WINDOW holds more than CEILING requests;
- the owed list (<source>-owed.json): everything the source listed that isn't stored
  yet. Nothing leaves it except by being fetched or forgotten by hand. What was never
  asked for is due at once. A page that fails is asked again at each of the next runs
  until ROUND tries in a row have failed; then it waits, longer after each round.

The pace and the owed list are written whole and synced, each as {"version": VERSION,
"data": ...}, and so is any other state a trickle source keeps (write_state,
read_state). A file written before they carried a version holds the data itself, and is
read as version 1. A file that cannot be read, is of another version, or does not hold
what was saved is damaged: it is set aside beside itself as <name>.damaged-<UTC time>,
an error naming it is logged, and that state starts fresh. Nothing in it is lost, and
the source goes on being collected: what a stopped collector misses can't be fetched
later.

MTGO is the first source (riffle.ingest.mtgo); a later event source reuses these with
its own name. Every time here is UTC, from the one clock (riffle.common.times).
"""

import json
from collections.abc import Callable
from dataclasses import asdict, dataclass
from datetime import date, datetime, timedelta
from pathlib import Path
from typing import Any, get_type_hints

from riffle.common import files, telemetry, times
from riffle.common.errors import Unreadable
from riffle.common.times import now as now
from riffle.config import data_dir

# The most requests in any WINDOW, whoever makes them.
CEILING = 5
# The pages a run may ask for.
LEVELS = tuple(range(1, CEILING + 1))
WINDOW = timedelta(minutes=15)
# The pauses taken when the source names no wait.
PAUSES = (timedelta(hours=3), timedelta(hours=6), timedelta(hours=12))
# A throttle this soon after the last pauses longer.
RECENT_THROTTLE = timedelta(hours=24)
# Tries in a row: a page that fails is asked again at each of the next two runs.
ROUND = 3
# A page asked for stays ready for the next request about this long.
READY = timedelta(hours=1)
# An owed item this young (by its own date) is retried within a day.
FRESH_DAYS = 30
# After its first round an owed item waits RETRY_FIRST, doubling with each round up to
# RETRY_FRESH; an older one waits RETRY_OLD, weekly.
RETRY_FIRST = timedelta(hours=1)
RETRY_FRESH = timedelta(days=1)
RETRY_OLD = timedelta(days=7)
# The version of the pace and owed files.
VERSION = 1
_log = telemetry.logger("trickle")


def stamp(t: datetime) -> str:
    """Write a time the trickle's way: riffle.common.times.stamp, to the second."""
    return times.stamp(t.replace(microsecond=0))


def write_state(path: Path, data: object) -> None:
    """Write a state file whole and synced, with its version."""
    files.write_versioned(path, VERSION, data)


def set_aside_damaged(path: Path, why: str) -> Path:
    """Move a damaged state file beside itself under a dated name.

    Log an error naming it.

    Returns:
        Where it was moved: <name>.damaged-<UTC time>, with -1, -2, and so on after a
        name taken.
    """
    aside = files.set_aside(path)
    _log.error(
        "%s is damaged (%s): set aside as %s, and its state starts fresh",
        path,
        why,
        aside.name,
    )
    return aside


def read_state[T](
    path: Path, build: Callable[[dict[str, Any]], T], fresh: Callable[[], T]
) -> T:
    """Read a state file written by write_state, as build makes it; fresh() when none.

    A file build can't make a state of, or that is damaged, is set aside
    (set_aside_damaged), and the state starts fresh.
    """
    try:
        saved = files.read_versioned(path, VERSION)
        return fresh() if saved is None else build(saved)
    except Unreadable as e:
        set_aside_damaged(path, e.why)
        return fresh()


def _record[T](kind: type[T], table: object, path: Path) -> T:
    """Build a saved record from a table.

    The table must hold each of its fields, of its type, and no other.

    Raises:
        Unreadable: The table is not such a record.
    """
    fields = get_type_hints(kind)
    if (
        not isinstance(table, dict)
        or table.keys() != fields.keys()
        or not all(isinstance(table[name], of) for name, of in fields.items())
    ):
        raise Unreadable(path, f"holds {table!r} where a {kind.__name__} should be")
    return kind(**table)


# ---- the request log ------------------------------------------------------------


@dataclass
class Request:
    """One request to a source, as the request log keeps it."""

    at: str
    """When it was sent, stamped in UTC."""
    url: str
    status: int | None
    """The answer's status; None when there was no answer at all."""
    bytes: int
    ms: int
    verdict: str
    """How the answer was read: whole, empty, missing, throttled, error, and so on."""
    note: str = ""


class RequestLog:
    """A source's request log: every request, one line each, appended and synced."""

    def __init__(self, source: str) -> None:
        """Open the log of the source named source."""
        self.path = data_dir() / f"{source}-requests.jsonl"

    def add(self, request: Request) -> None:
        """Append a request."""
        files.append_line(self.path, json.dumps(asdict(request)))

    def since(self, start: datetime) -> list[Request]:
        """Return the requests at or after start, oldest first.

        It reads back from the end of the file, only as far as it needs: the log only
        grows.
        """
        if not self.path.exists():
            return []
        size = self.path.stat().st_size
        block = 1 << 16
        while True:
            with self.path.open("rb") as f:
                f.seek(max(0, size - block))
                lines = f.read().decode("utf-8", errors="replace").splitlines()
            if block < size:
                # The first line may be cut.
                lines = lines[1:]
            rows = [r for line in lines if (r := _request(line)) is not None]
            if block >= size or (rows and times.parse(rows[0].at) < start):
                return [r for r in rows if times.parse(r.at) >= start]
            block *= 4

    def count(self, start: datetime) -> int:
        """Count the requests at or after start."""
        return len(self.since(start))


def _request(line: str) -> Request | None:
    """Read a log line; None for one that is not a request, such as a line cut off."""
    try:
        request = Request(**json.loads(line))
        times.parse(request.at)
    except (ValueError, TypeError):
        return None
    return request


# ---- the pace -------------------------------------------------------------------


@dataclass
class Pace:
    """How hard a source is asked: pages a run, and any pause it asked for."""

    level: int = LEVELS[0]
    paused_until: str | None = None
    last_throttle: str | None = None
    pause_step: int = 0
    """Which of PAUSES the last throttle took."""
    why: str = ""
    """What the source said, for the last pause."""
    oldest_first: bool = False
    """Whether the next run's first event never asked for is the oldest."""

    def paused(self, at: datetime) -> datetime | None:
        """When the pause ends, while there is one."""
        if self.paused_until is None:
            return None
        until = times.parse(self.paused_until)
        return until if until > at else None

    def budget(self, log: RequestLog, at: datetime) -> int:
        """Pages this run may fetch: the level's, cut to what the ceiling leaves."""
        return max(0, min(self.level, CEILING - log.count(at - WINDOW)))

    def all_whole(self) -> bool:
        """Add a page a run, up to the ceiling, after a run with every answer whole.

        Returns:
            Whether the level rose.
        """
        if self.level >= LEVELS[-1]:
            return False
        self.level += 1
        return True

    def throttled(
        self, at: datetime, why: str, wait: timedelta | None = None
    ) -> datetime:
        """Pause as the source asked, and ask a page a run fewer.

        The pause is as long as the source says, else one of PAUSES, longer each time it
        happens again within RECENT_THROTTLE.

        Returns:
            When the pause ends.
        """
        again = (
            self.last_throttle is not None
            and at - times.parse(self.last_throttle) <= RECENT_THROTTLE
        )
        self.pause_step = min(self.pause_step + 1, len(PAUSES) - 1) if again else 0
        until = at + (
            PAUSES[self.pause_step] if wait is None else max(wait, timedelta(0))
        )
        self.paused_until, self.last_throttle, self.why = stamp(until), stamp(at), why
        self.level = max(LEVELS[0], self.level - 1)
        return until


def pace_path(source: str) -> Path:
    """Return where a source's pace is kept."""
    return data_dir() / f"{source}-pace.json"


def load_pace(source: str) -> Pace:
    """Read the saved pace, its level within LEVELS.

    Return a new pace when none was saved or it is damaged.
    """
    path = pace_path(source)

    def build(saved: dict[str, Any]) -> Pace:
        pace = _record(Pace, saved, path)
        pace.level = min(max(pace.level, LEVELS[0]), LEVELS[-1])
        return pace

    return read_state(path, build, Pace)


def save_pace(source: str, pace: Pace) -> None:
    """Save a source's pace, whole and synced."""
    write_state(pace_path(source), asdict(pace))


# ---- the owed list ----------------------------------------------------------------


@dataclass
class Owed:
    """Something a source listed that isn't stored yet, and how asking for it went."""

    day: str
    """The item's own date, by the source's clock."""
    found: str
    """When it was first listed, stamped in UTC."""
    tries: int = 0
    """Misses: answers believed empty, 404s, and redirects."""
    last_try: str | None = None
    last: str = ""
    """What the last try came to."""
    asks: int = 0
    """Every try, whatever it came to."""
    again: int = 0
    """Retries left in its round, one at each of the next runs."""
    rounds: int = 0
    """Waits so far, which say how long the next one is."""

    def warm(self) -> bool:
        """Say whether it is in a round not over.

        Its last try failed, and a page that was slow to build is ready for the next
        request.
        """
        return self.again > 0

    def ready(self, at: datetime) -> bool:
        """Say whether it is in a round not over and was asked within READY.

        The page its last try started building is ready now. A round whose next run came
        late starts cold.
        """
        return self.warm() and at - times.parse(str(self.last_try)) < READY

    def retry_at(self) -> datetime | None:
        """Return when it is due again; None when never asked for, and so due now.

        It is due at the next run while its round lasts. After the round, it waits
        RETRY_FIRST after the last try, doubling with each round up to RETRY_FRESH while
        FRESH_DAYS young at that try, else RETRY_OLD.
        """
        if self.last_try is None:
            return None
        last = times.parse(self.last_try)
        old = (last.date() - date.fromisoformat(self.day)).days > FRESH_DAYS
        if self.warm():
            return last
        if old:
            return last + RETRY_OLD
        return last + min(
            RETRY_FIRST * (1 << min(max(self.rounds, 1) - 1, 10)), RETRY_FRESH
        )

    def due(self, at: datetime) -> bool:
        """Say whether it is due at at."""
        retry = self.retry_at()
        return retry is None or at >= retry

    def tried(self, at: datetime, outcome: str, miss: bool) -> None:
        """Count a failed try: it starts a round, or goes on with the one it is in.

        A round that is over adds a wait.
        """
        self.last_try, self.last = stamp(at), outcome
        self.tries += miss
        self.asks += 1
        self.again = self.again - 1 if self.again else ROUND - 1
        if not self.again:
            self.rounds += 1


def owed_path(source: str) -> Path:
    """Return where a source's owed list is kept."""
    return data_dir() / f"{source}-owed.json"


def load_owed(source: str) -> dict[str, Owed]:
    """Read the saved owed list; an empty one when none was saved or it is damaged."""
    path = owed_path(source)
    return read_state(
        path,
        lambda saved: {key: _record(Owed, value, path) for key, value in saved.items()},
        dict,
    )


def save_owed(source: str, owed: dict[str, Owed]) -> None:
    """Save a source's owed list, whole and synced."""
    write_state(owed_path(source), {k: asdict(v) for k, v in owed.items()})


def set_aside_path(source: str) -> Path:
    """Return where a source keeps the owed items it will never ask for."""
    return data_dir() / f"{source}-owed-set-aside.jsonl"


def set_aside(source: str, key: str, entry: Owed, why: str, at: datetime) -> None:
    """Keep an owed item never to be asked for: one line, with why and when, synced."""
    files.append_line(
        set_aside_path(source),
        json.dumps({"key": key, "why": why, "at": stamp(at), **asdict(entry)}),
    )
