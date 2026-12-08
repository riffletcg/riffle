"""Empty answers: a price list with no rows, a Cardmarket game with no guide.

Nothing is kept for one, so the next run asks again. Each store remembers how long each
of its lists has been empty, so one a source stops publishing turns into a warning
instead of passing quietly. The count is a state file of the store's
(riffle.watch.watching.state):

    <data_dir>/<store>/empty-answers.json
        {"version": 1, "data": {"<list>": {"what": "empty", "first": <UTC>,
            "last": <UTC>, "runs": 3}}}

Every run asks again however long it's been: a price day can't be fetched later, so
nothing backs off. An answer with data clears the entry. A file that can't be read is
set aside and its counts start again. Only a run that holds the store's lock
(riffle.watch.watching.held) counts, so no two runs write one store's file at once.

Until 2026-12-07 every store shared one file, <data_dir>/empty-answers.json, keyed
"<store>/<list>". A store with no file of its own yet starts from its entries there; the
shared file is left as it is.
"""

from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from typing import Any

from riffle.common.errors import Unreadable
from riffle.common.files import read_json
from riffle.config import data_dir
from riffle.progress import Step
from riffle.watch import watching

NAME = "empty-answers.json"
# How long a list may answer empty, in a row, before that's a warning: the same for
# every store, whatever its pace, since a source that publishes nothing for a day is
# worth a look.
WARN_AFTER = timedelta(days=1)


@dataclass(frozen=True)
class Empty:
    """A run of empty answers from one list."""

    what: str
    """What came back: "empty", "no guide"."""
    first: datetime
    """UTC, the first of this run of empty answers."""
    last: datetime
    """UTC, this one."""
    runs: int
    """Empty answers in a row, this one included."""

    @property
    def warns(self) -> bool:
        """Say whether the list has answered empty for WARN_AFTER or longer."""
        return self.last - self.first >= WARN_AFTER


def _shared(store: str) -> dict[str, Any]:
    """Return a store's entries in the file every store shared before.

    Return none when that file can't be read.
    """
    try:
        found = read_json(data_dir() / NAME, {})
    except Unreadable:
        return {}
    if not isinstance(found, dict):
        return {}
    prefix = f"{store}/"
    return {
        key.removeprefix(prefix): value
        for key, value in found.items()
        if key.startswith(prefix)
    }


def _load(store: str) -> dict[str, Any]:
    """Return a store's counts: its own file's, else its entries in the shared one."""
    if (data_dir() / store / NAME).exists():
        return watching.state(store, NAME, locked=True)[0]
    return _shared(store)


def record(key: str, what: str, at: datetime) -> Empty:
    """Count one more empty answer for key, "<store>/<list>".

    The count starts again when what changes.
    """
    store, _, name = key.partition("/")
    at = at.astimezone(UTC)
    entries = _load(store)
    seen = entries.get(name)
    try:
        if not isinstance(seen, dict) or seen.get("what") != what:
            raise ValueError(what)
        first, runs = datetime.fromisoformat(seen["first"]), int(seen["runs"]) + 1
    except (KeyError, TypeError, ValueError):
        first, runs = at, 1
    entries[name] = {
        "what": what,
        "first": first.isoformat(timespec="seconds"),
        "last": at.isoformat(timespec="seconds"),
        "runs": runs,
    }
    watching.save_state(store, NAME, entries)
    return Empty(what, first, at, runs)


def clear(key: str, at: datetime) -> None:
    """Forget key's empty answers: it answered with data."""
    store, _, name = key.partition("/")
    entries = _load(store)
    if entries.pop(name, None) is not None:
        watching.save_state(store, NAME, entries)


def report(step: Step, key: str, what: str, at: datetime) -> Empty:
    """Record an empty answer and end step with it.

    It's a note until the list has answered empty for WARN_AFTER, a warning from then
    on. Never a failure: the next run asks again.
    """
    empty = record(key, what, at)
    if empty.warns:
        since = empty.first.astimezone(UTC).date()
        step.warn(
            f"{what} since {since} ({empty.runs} runs in a row); asked again every run"
        )
    else:
        step.ok(f"{what}, nothing kept; asked again next run")
    return empty
