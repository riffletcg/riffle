"""Answers that held nothing: a price list with no rows, a Cardmarket game with no guide.

Nothing is kept for one, so the next run asks again. This file remembers how long each has
been empty, so one a source stops publishing turns into a warning instead of passing quietly:

    <data_dir>/empty-answers.json    {"<source>/<list>": {"what": "empty", "first": <UTC>,
                                                          "last": <UTC>, "runs": 3}}

Every run asks again however long it's been: a price day can't be fetched later, so nothing
backs off. An answer with data clears the entry. An unreadable file starts the counts again.

Every store's watch and the sync share the file, each under a lock of its own, so a change is
read, made, and written back under the file's lock (empty-answers.lock, beside it): two jobs
at once each wait a moment for the other, and neither's count is lost.
"""

import json
from contextlib import AbstractContextManager
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

from riffle import files, locks, times
from riffle.config import data_dir
from riffle.progress import Step

WARN_AFTER = 7  # empty runs in a row before one is a warning


@dataclass(frozen=True)
class Empty:
    what: str  # what came back: "empty", "no guide"
    first: datetime  # UTC, the first of this run of empty answers
    runs: int  # empty answers in a row, this one included


def path() -> Path:
    return data_dir() / "empty-answers.json"


def lock_path() -> Path:
    return path().with_suffix(".lock")


def _turn() -> AbstractContextManager[bool]:
    """This run's turn at the file, waited for."""
    return locks.held(lock_path(), wait=True)


def _load() -> dict[str, dict]:
    return files.read_json_object(path())


def _save(entries: dict[str, dict]) -> None:
    dest = path()
    with files.replacing(dest) as part:
        part.write_text(json.dumps(entries, indent=1, sort_keys=True) + "\n", encoding="utf-8")


def record(key: str, what: str, at: datetime | None = None) -> Empty:
    """One more empty answer for key. The count starts again when what came back changes."""
    at = (at or times.now()).astimezone(UTC)
    with _turn():
        entries = _load()
        seen = entries.get(key)
        try:
            if not isinstance(seen, dict) or seen.get("what") != what:
                raise ValueError
            first, runs = datetime.fromisoformat(seen["first"]), int(seen["runs"]) + 1
        except (KeyError, TypeError, ValueError):
            first, runs = at, 1
        stamp = at.astimezone(UTC).isoformat(timespec="seconds")
        entries[key] = {
            "what": what,
            "first": first.isoformat(timespec="seconds"),
            "last": stamp,
            "runs": runs,
        }
        _save(entries)
    return Empty(what, first, runs)


def clear(key: str) -> None:
    """key answered with data: forget its empty answers."""
    with _turn():
        entries = _load()
        if entries.pop(key, None) is not None:
            _save(entries)


def report(step: Step, key: str, what: str, at: datetime | None = None) -> Empty:
    """Record an empty answer and end step with it: a note until it's been WARN_AFTER runs in a
    row, a warning from then on. Never a failure: the next run asks again."""
    empty = record(key, what, at)
    if empty.runs < WARN_AFTER:
        step.ok(f"{what}, nothing kept; asked again next run")
    else:
        since = empty.first.astimezone(UTC).date()
        step.warn(f"{what} since {since} ({empty.runs} runs in a row); asked again every run")
    return empty
