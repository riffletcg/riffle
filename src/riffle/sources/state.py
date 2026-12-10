"""A source's collector state, how it is written, and how an outcome changes it.

The state belongs to no provider. A collect loop reads it from the source's state
directory, hands it to the provider, calls ``record`` after each exchange, and writes it
back; ``dump`` and ``load`` turn it into the files of that directory and back. Each file
carries a version. A file that cannot be read, or whose version is not this one, is an
error and is never replaced by an empty one: an owed list or a pause is not something to
lose quietly.
"""

from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from datetime import date, datetime
from typing import Any, NamedTuple

from riffle.common import hashing, times
from riffle.common.errors import Unreadable
from riffle.sources.contract import KEEPS, Fetched, Outcome
from riffle.sources.http import Sent
from riffle.sources.pace import Budget, Limits, Pace
from riffle.sources.queue import Owed

VERSION = 1
WARN_AFTER = 7
FILES = (
    "not_before.json",
    "etags.json",
    "empties.json",
    "pace.json",
    "budget.json",
    "owed.json",
    "sweep.json",
)


class Validator(NamedTuple):
    """An ETag, and the SHA-256 of the kept body it was served with."""

    etag: str
    sha256: str


@dataclass
class Empties:
    """A run of answers that held nothing, for one feed."""

    what: str
    first: datetime
    last: datetime
    runs: int = 1

    @property
    def warns(self) -> bool:
        """Say whether the run is long enough that a person should look."""
        return self.runs >= WARN_AFTER


@dataclass
class State:
    """Everything one source's collector remembers between runs."""

    not_before: dict[str, datetime] = field(default_factory=dict)
    """Per feed, when the source asked not to be asked before."""
    etags: dict[str, Validator] = field(default_factory=dict)
    """Per feed, the ETag its last kept body was served with and that body's SHA-256."""
    digests: dict[str, str] = field(default_factory=dict)
    """Per feed, the SHA-256 of its last capture's body.

    It is read from the store, not a file."""
    empties: dict[str, Empties] = field(default_factory=dict)
    pace: Pace = field(default_factory=Pace)
    budget: Budget = field(default_factory=Budget)
    owed: dict[str, Owed] = field(default_factory=dict)
    """A queue source's owed items, by key."""
    sweep: dict[str, Any] = field(default_factory=dict)
    """What only the source's own provider keeps, such as a queue source's place in its
    index pages. Its shape is the provider's, and it must be plain JSON."""

    def etag(self, feed: str) -> str | None:
        """Return the ETag to ask a feed with, or None to ask it unconditionally.

        An ETag is sent only while the body it came with is the feed's last capture, so
        a 304 always stands for bytes the store holds and has compared, whoever wrote
        since.
        """
        held = self.etags.get(feed)
        return (
            held.etag
            if held is not None and held.sha256 == self.digests.get(feed)
            else None
        )

    def count(self, sent: Iterable[Sent], limits: Limits, kind: str = "") -> None:
        """Count the requests sent against the source's pace and its day's budget."""
        for request in sent:
            self.pace.sent(request.at, limits)
            self.budget.count(request.at, kind or "other")

    def record(
        self,
        feed: str,
        fetched: Fetched,
        sent: Iterable[Sent],
        limits: Limits,
        now: datetime,
        kind: str = "",
    ) -> None:
        """Change the state by one exchange's outcome and the requests it took.

        A throttle pauses the source and sets the feed's not-before time. A failure to
        answer backs the source off. An empty answer is counted, and anything kept ends
        the count. An ETag and a digest are taken only from a body kept whole.
        """
        self.count(sent, limits, kind)
        outcome = fetched.outcome
        if outcome is Outcome.THROTTLED:
            why = f"{fetched.status_line or 'the source'} asked for a pause"
            until = self.pace.throttled(now, limits, why, fetched.not_before)
            self.not_before[feed] = until
            return
        if outcome is Outcome.TRANSPORT:
            self.pace.failed(now, limits, fetched.detail or "no answer")
            return
        self.pace.answered()
        self.not_before.pop(feed, None)
        if outcome is Outcome.EMPTY:
            seen = self.empties.get(feed)
            what = fetched.detail or "empty"
            if seen is not None and seen.what == what:
                seen.last, seen.runs = now, seen.runs + 1
            else:
                self.empties[feed] = Empties(what, now, now)
        elif outcome in KEEPS:
            self.empties.pop(feed, None)
            digest = self.digests[feed] = hashing.sha256(fetched.body or b"")
            etag = fetched.header("ETag")
            if etag is None:
                self.etags.pop(feed, None)
            else:
                self.etags[feed] = Validator(etag, digest)


def owed_table(owed: Owed) -> dict[str, Any]:
    """Return an owed item as the table a state file holds."""
    return {
        "day": owed.day.isoformat(),
        "found": times.stamp(owed.found),
        "asks": owed.asks,
        "misses": owed.misses,
        "last_try": times.stamp_optional(owed.last_try),
        "last": owed.last,
        "again": owed.again,
        "rounds": owed.rounds,
    }


def read_owed(table: Mapping[str, Any]) -> Owed:
    """Build an owed item from the table a state file holds."""
    return Owed(
        day=date.fromisoformat(table["day"]),
        found=times.parse(table["found"]),
        asks=int(table["asks"]),
        misses=int(table["misses"]),
        last_try=times.parse_optional(table["last_try"]),
        last=str(table["last"]),
        again=int(table["again"]),
        rounds=int(table["rounds"]),
    )


def dump(state: State) -> dict[str, dict[str, Any]]:
    """Return each state file's content, by file name, ready to write as JSON."""
    pace = state.pace
    files: dict[str, dict[str, Any]] = {
        "not_before.json": {
            feed: times.stamp(at) for feed, at in state.not_before.items()
        },
        "etags.json": {feed: tag._asdict() for feed, tag in state.etags.items()},
        "empties.json": {
            feed: {
                "what": e.what,
                "first": times.stamp(e.first),
                "last": times.stamp(e.last),
                "runs": e.runs,
            }
            for feed, e in state.empties.items()
        },
        "pace.json": {
            "recent": [times.stamp(at) for at in pace.recent],
            "paused_until": times.stamp_optional(pace.paused_until),
            "why": pace.why,
            "last_throttle": times.stamp_optional(pace.last_throttle),
            "pause_step": pace.pause_step,
            "failures": pace.failures,
            "level": pace.level,
        },
        "budget.json": {
            day.isoformat(): dict(kinds) for day, kinds in state.budget.days.items()
        },
        "owed.json": {key: owed_table(o) for key, o in state.owed.items()},
        "sweep.json": dict(state.sweep),
    }
    return {name: {"version": VERSION, "data": data} for name, data in files.items()}


def _data(files: Mapping[str, Any], name: str) -> dict[str, Any]:
    """Return one state file's data; empty when the file is not there yet."""
    held = files.get(name)
    if held is None:
        return {}
    if not isinstance(held, dict) or not isinstance(held.get("data"), dict):
        raise Unreadable(name, "is not a state file: it has no data table")
    if held.get("version") != VERSION:
        raise Unreadable(
            name,
            f"is version {held.get('version')!r}, and this Riffle reads version "
            f"{VERSION}",
        )
    data: dict[str, Any] = held["data"]
    return data


def load(files: Mapping[str, Any], digests: Mapping[str, str] | None = None) -> State:
    """Build the state from its files' contents, by name, and the store's last digests.

    Raises:
        Unreadable: A file is there and is not this version's state. Nothing is reset.
    """
    try:
        pace = _data(files, "pace.json")
        return State(
            not_before={
                feed: times.parse(at)
                for feed, at in _data(files, "not_before.json").items()
            },
            # An ETag kept before its body's SHA-256 was kept beside it is never sent:
            # its feed is asked for whole once, and the answer gives it both.
            etags={
                feed: Validator(str(tag["etag"]), str(tag["sha256"]))
                for feed, tag in _data(files, "etags.json").items()
                if not isinstance(tag, str)
            },
            digests=dict(digests or {}),
            empties={
                feed: Empties(
                    e["what"],
                    times.parse(e["first"]),
                    times.parse(e["last"]),
                    int(e["runs"]),
                )
                for feed, e in _data(files, "empties.json").items()
            },
            pace=Pace(
                recent=[times.parse(at) for at in pace.get("recent", [])],
                paused_until=times.parse_optional(pace.get("paused_until")),
                why=str(pace.get("why", "")),
                last_throttle=times.parse_optional(pace.get("last_throttle")),
                pause_step=int(pace.get("pause_step", 0)),
                failures=int(pace.get("failures", 0)),
                level=int(pace.get("level", 1)),
            ),
            budget=Budget(
                {
                    date.fromisoformat(day): {
                        str(kind): int(n) for kind, n in kinds.items()
                    }
                    for day, kinds in _data(files, "budget.json").items()
                }
            ),
            owed={key: read_owed(o) for key, o in _data(files, "owed.json").items()},
            sweep=_data(files, "sweep.json"),
        )
    except (KeyError, TypeError, ValueError, AttributeError) as e:
        raise Unreadable(
            "the source's state", f"a state file does not hold what it should ({e!r})"
        ) from e
