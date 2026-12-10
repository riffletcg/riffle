"""What every store's watch shares.

Its lock, its log, the ETags it last kept, how a list kept in a run (riffle.runs) is
logged and said, what's set aside, and the watch of a store's lists, each asked when
it's due:

    <data_dir>/<store>/watch.lock
        one run at a time a store
    <data_dir>/<store>/watch/<month>.jsonl
        every check made in that month (UTC): when, which list, what came; for a list
        kept, its stamp, file, size, and the SHA-256 of the list and of the file, which
        riffle.ops.checks checks
    <data_dir>/<store>/watch/<month>.summary.json
        what a run needs of a month it no longer reads (summarize)
    <data_dir>/<store>/watch-etags.json
        the ETag of each list last kept
    <data_dir>/<store>/aside/
        what a watch fetched and couldn't keep as a list, named by when it was fetched,
        and a state file that couldn't be read (state)

A store's state files (state, save_state) each hold {"version": VERSION, "data": {...}}.
One that can't be read, or is of another version, is set aside, an error names it, and
its state starts again: a collector never stops over its own state, since what it misses
can't be fetched later. Every file here is written whole and synced
(riffle.common.files), and every log line is synced as it's added.

Until 2026-10-05 the log was one file, <store>/watch.jsonl, read whole at every firing
and walked once for each list: Cardmarket's took 41 seconds a firing that day, a week
in. The first run that holds a store's lock moves it to the month file of its last entry
(moved). A run reads the months from lateness.WINDOW before it on (read): two files,
three on 1 and 2 March. What its rules need from before that, each list's last check and
when each list it got in the last lateness.HISTORY could first have been online, comes
from the summaries.
"""

import json
import os
import re
import time
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from contextlib import contextmanager, suppress
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from typing import Any, TypeGuard

from riffle import locks, net, runs, times
from riffle.common import files as common_files
from riffle.common import hashing, telemetry
from riffle.common.errors import Unreadable
from riffle.common.files import append_line, atomic_write
from riffle.common.words import count
from riffle.config import data_dir
from riffle.progress import Step, Tracker, failure
from riffle.watch import cadence, lateness

# Each is watched by `riffle watch <store>`.
STORES = (
    "cardkingdom",
    "manapool",
    "cardmarket",
    "tcgcsv",
    "mtgjson",
    "goatbots",
    "scryfall",
)
# The version of a store's state files (state).
VERSION = 1


@dataclass
class Watch:
    """What one run of a store's watch did with its lists."""

    # Another run held the store: nothing asked.
    busy: bool = False
    # Labels of the lists kept this run.
    kept: list[str] = field(default_factory=list)
    # The list asked for was kept already.
    same: list[str] = field(default_factory=list)
    # Answered with no rows.
    empty: list[str] = field(default_factory=list)
    # Each failure, as (label, why).
    failed: list[tuple[str, str]] = field(default_factory=list)
    # Not due, so not asked (riffle.watch.cadence).
    waiting: list[str] = field(default_factory=list)


def log_path(store: str, when: datetime) -> Path:
    """Return the month file a check made at `when` is logged in."""
    return data_dir() / store / "watch" / f"{when.astimezone(UTC):%Y-%m}.jsonl"


def _old_path(store: str) -> Path:
    return data_dir() / store / "watch.jsonl"


def _summary_path(path: Path) -> Path:
    return path.with_name(f"{path.stem}.summary.json")


def _months(store: str) -> list[Path]:
    return sorted((data_dir() / store / "watch").glob("????-??.jsonl"))


def files(store: str) -> list[Path]:
    """Return the store's log files, oldest first.

    The one file kept before 2026-10-05 comes first while it's still there (moved), then
    each month's.
    """
    old = _old_path(store)
    return [old, *_months(store)] if old.exists() else _months(store)


def _tags_path(store: str) -> Path:
    return data_dir() / store / "watch-etags.json"


@contextmanager
def held(store: str, clock: Callable[[], datetime] = times.now) -> Iterator[bool]:
    """Say whether this run holds the store's watch lock (riffle.locks.held).

    A run that holds it first moves the log kept before 2026-10-05 (moved), by the run's
    clock.
    """
    with locks.held(data_dir() / store / "watch.lock") as mine:
        if mine:
            moved(store, clock())
        yield mine


def at(now: datetime) -> str:
    """Return a log entry's time: to the second, UTC."""
    return runs.name(now.replace(microsecond=0))


def log(store: str, entry: dict[str, Any]) -> None:
    """Log an entry in the month file of its time, synced.

    Raises:
        ValueError: The entry has no time of its own (at) to be logged by.
    """
    when = runs.parse(str(entry.get("at", "")))
    if when is None:
        raise ValueError(f"a log entry with no time of its own: {entry!r}")
    append_line(log_path(store, when), json.dumps(entry))


def _parsed(text: str) -> list[dict[str, Any]]:
    """Return a JSON-lines text's objects, oldest first.

    A line that isn't a JSON object is left out.

    riffle.ops.checks names such a line in a watch log.
    """
    found = []
    for line in text.splitlines():
        with suppress(ValueError):
            entry = json.loads(line)
            if isinstance(entry, dict):
                found.append(entry)
    return found


def lines(path: Path) -> list[dict[str, Any]]:
    """Return a JSON-lines file's objects, oldest first (_parsed); none with no file."""
    try:
        return _parsed(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return []


def entries(store: str) -> list[dict[str, Any]]:
    """Return the store's whole log, oldest first.

    A run reads only what it needs (read).
    """
    return [entry for path in files(store) for entry in lines(path)]


def back(store: str) -> Iterator[dict[str, Any]]:
    """Yield the store's log newest first, by month, read only as far as it's taken."""
    for path in reversed(files(store)):
        yield from reversed(lines(path))


def moved(store: str, now: datetime) -> None:
    """Move the log kept in one file before 2026-10-05 to its last entry's month file.

    An old log with no entry whose time can be read goes to now's month. A month file
    there already keeps its lines, after the old file's; the old file goes last, so a
    move cut off is finished by the next run, with no line lost or doubled.
    """
    old = _old_path(store)
    try:
        text = old.read_text(encoding="utf-8")
    except FileNotFoundError:
        return
    stamps = (runs.parse(str(entry.get("at", ""))) for entry in reversed(_parsed(text)))
    dest = log_path(store, next(filter(None, stamps), None) or now)
    dest.parent.mkdir(parents=True, exist_ok=True)
    try:
        there = dest.read_text(encoding="utf-8")
    except FileNotFoundError:
        old.replace(dest)
        return
    if not there.startswith(text):
        atomic_write(
            dest, text + ("\n" if text and not text.endswith("\n") else "") + there
        )
    old.unlink()


def _carried(carry: Mapping[str, dict[str, Any]]) -> list[dict[str, Any]]:
    """Return the entries a summary carries, oldest first.

    For each list: its last check answered, when that isn't its last check, and its last
    check.
    """
    found = []
    for kept in carry.values():
        last, ok = kept.get("last"), kept.get("ok")
        if isinstance(ok, dict) and ok != last:
            found.append(ok)
        if isinstance(last, dict):
            found.append(last)
    return sorted(found, key=lambda entry: str(entry.get("at", "")))


def by_list(found: Iterable[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    """Return a log's entries by list name, each list's oldest first."""
    out: dict[str, list[dict[str, Any]]] = {}
    for entry in found:
        name = entry.get("list")
        if isinstance(name, str):
            out.setdefault(name, []).append(entry)
    return out


def summarize(
    found: list[dict[str, Any]], carry: Mapping[str, dict[str, Any]]
) -> dict[str, Any]:
    """Return what a run needs of a month's entries once it no longer reads them.

    It adds them to what the summary of the month before carries. Per list, in lists:
    its checks, failures, longest fetch in seconds, and when each list got that month
    could first have been online, by its made (online; a list got again in a later month
    has a bound in each, and read keeps the first); in carry: its last check and its
    last check answered (not failed), this month or before. A run's last check of each
    list, tcgcsv's last whole day and Cardmarket's lists never served read the carry for
    what came before the months they read.
    """
    before = by_list(_carried(carry))
    lists: dict[str, dict[str, Any]] = {}
    out = {name: dict(kept) for name, kept in carry.items()}
    for name, mine in by_list(found).items():
        made = checks(mine, name)
        seen = {
            runs.parse(str(entry.get("made", ""))) for entry in before.get(name, [])
        }
        bounds = online(before.get(name, []) + mine, name)
        fetches = [float(entry["seconds"]) for entry in mine if _seconds(entry)]
        lists[name] = {
            "checks": len(made),
            "failures": sum(failed for _v, failed in made),
            "longest": max(fetches, default=0.0),
            "online": {
                runs.name(m): runs.name(b) for m, b in bounds.items() if m not in seen
            },
        }
        for entry in mine:
            if "result" in entry and runs.parse(str(entry.get("at", ""))) is not None:
                kept = out.setdefault(name, {})
                kept["last"] = entry
                if entry["result"] != "failed":
                    kept["ok"] = entry
    return {"lists": lists, "carry": out}


def _seconds(entry: dict[str, Any]) -> bool:
    seconds = entry.get("seconds")
    return isinstance(seconds, int | float) and not isinstance(seconds, bool)


def _readable(found: object) -> TypeGuard[dict[str, Any]]:
    """Say whether a summary read back has the shape summarize gives it."""
    if not isinstance(found, dict):
        return False
    lists, carry = found.get("lists"), found.get("carry")
    return (
        isinstance(lists, dict)
        and isinstance(carry, dict)
        and all(
            isinstance(each, dict) and isinstance(each.get("online"), dict)
            for each in lists.values()
        )
        and all(isinstance(kept, dict) for kept in carry.values())
    )


def _summary(
    months: list[Path], i: int, keep: bool, made: dict[int, dict[str, Any]]
) -> dict[str, Any]:
    """Return the summary of months[i] (summarize).

    That's its .summary.json, or, when that's missing or can't be read, one made from
    the month and the summary of the month before, and written when keep (the run holds
    the store's lock). made holds those a read has already.
    """
    if i in made:
        return made[i]
    path = _summary_path(months[i])
    try:
        found = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        found = None
    if not _readable(found):
        carry = _summary(months, i - 1, keep, made)["carry"] if i else {}
        found = summarize(lines(months[i]), carry)
        if keep:
            atomic_write(path, json.dumps(found))
    made[i] = found
    return found


@dataclass(frozen=True)
class Read:
    """What a run reads of a store's log (read)."""

    # What the summary before the months read carries, then their entries.
    entries: list[dict[str, Any]]
    # By list: online bounds from the summaries.
    online: dict[str, dict[datetime, datetime]]


def read(store: str, now: datetime, keep: bool = False) -> Read:
    """Return the store's log as a run at `now` needs it.

    That's the month files from lateness.WINDOW before now on, whole, after what the
    summary of the month before them carries; and, from the summaries of the months in
    the lateness.HISTORY before them, when each list got could first have been online,
    the oldest month's for a list got twice. A summary missing is made (_summary), and
    written when keep.
    """
    months = _months(store)
    first = f"{(now - lateness.WINDOW).astimezone(UTC):%Y-%m}"
    year = f"{(now - lateness.HISTORY).astimezone(UTC):%Y-%m}"
    older = [path for path in months if path.stem < first]
    made: dict[int, dict[str, Any]] = {}
    bounds: dict[str, dict[datetime, datetime]] = {}
    for i, path in enumerate(older):
        if path.stem >= year:
            for name, summed in _summary(months, i, keep, made)["lists"].items():
                found = bounds.setdefault(name, {})
                for m, b in summed["online"].items():
                    when, bound = runs.parse(str(m)), runs.parse(str(b))
                    if when is not None and bound is not None:
                        found.setdefault(when, bound)
    entries = (
        _carried(_summary(months, len(older) - 1, keep, made)["carry"]) if older else []
    )
    entries += lines(_old_path(store))
    entries += [entry for path in months[len(older) :] for entry in lines(path)]
    return Read(entries, bounds)


def checks(found: list[dict[str, Any]], name: str) -> list[tuple[datetime, bool]]:
    """Return each check of one list in a store's log: when, and whether it failed."""
    out = []
    for entry in found:
        when = runs.parse(str(entry.get("at", "")))
        if entry.get("list") == name and when is not None and "result" in entry:
            out.append((when, entry["result"] == "failed"))
    return out


# A check that got a new list: tcgcsv's says "new".
FOUND = ("kept", "new")


def online(
    found: list[dict[str, Any]],
    name: str,
    known: Mapping[datetime, datetime] | None = None,
) -> dict[datetime, datetime]:
    """Return when each list a check of it got could first have been online.

    They are given by when each list was made.

    That's the last check before that got nothing new, or its made if that came later. A
    failed check tells nothing, so it's passed over. known holds those got before found
    (read's online), and a list got again keeps when it was first got.
    """
    out: dict[datetime, datetime] = dict(known or {})
    # The last check that got nothing new.
    last: datetime | None = None
    for entry in found:
        when = runs.parse(str(entry.get("at", "")))
        result = entry.get("result")
        if (
            entry.get("list") == name
            and when is not None
            and result not in (None, "failed")
        ):
            made = runs.parse(str(entry.get("made", "")))
            if result in FOUND and made is not None and made not in out:
                out[made] = made if last is None else max(made, last)
            last = when
    return out


def longest(
    found: list[dict[str, Any]], name: str, now: datetime, within: timedelta
) -> timedelta:
    """Return the longest fetch of one list logged in the `within` before now."""
    most = 0.0
    for entry in found:
        when = runs.parse(str(entry.get("at", "")))
        seconds = entry.get("seconds")
        if (
            entry.get("list") == name
            and when is not None
            and now - when <= within
            and isinstance(seconds, int | float)
        ):
            most = max(most, float(seconds))
    return timedelta(seconds=most)


def load_tags(store: str) -> dict[str, str]:
    """Return each store list's last kept ETag; none when the file can't be read.

    They only save downloads: a list asked without its ETag is read whole and compared.
    """
    try:
        found = json.loads(_tags_path(store).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(found, dict):
        return {}
    return {k: v for k, v in found.items() if isinstance(k, str) and isinstance(v, str)}


def save_tags(store: str, tags: dict[str, str]) -> None:
    """Keep the ETag of each of the store's lists, written whole and synced."""
    atomic_write(_tags_path(store), json.dumps(tags, indent=1, sort_keys=True))


def slug(name: str) -> str:
    """Return a list's name as a folder name: "Pokemon Japan" is pokemon-japan."""
    return re.sub(r"[^a-z0-9]+", "-", name.casefold()).strip("-")


def size(n: int) -> str:
    """Write a size to read at a glance.

    A difference is often a few kilobytes, or bytes.
    """
    if n >= 1e6:
        return f"{n / 1e6:,.1f} MB"
    return f"{n / 1e3:,.0f} KB" if n >= 1e3 else f"{n:,} bytes"


def end(step: Step, note: str, notes: Sequence[str] = ()) -> None:
    """End step with note: a warning, with the notes after it, when there are any."""
    if notes:
        step.warn("; ".join([note, *notes]))
    else:
        step.ok(note)


def how(kept: runs.Kept) -> str:
    """Say how a list was kept.

    It reads like "a new run, 5.6 MB kept twice" or "a difference of 50 KB".
    """
    if kept.kind == "base":
        return f"a new run, {size(kept.stored // 2)} kept twice"
    return f"a difference of {size(kept.stored)}"


def record(kept: runs.Kept) -> dict[str, Any]:
    """Return a kept list as its log entry says it, file relative to the data folder."""
    return {
        "result": "kept",
        "made": kept.stamp,
        "kind": kept.kind,
        "file": kept.path.relative_to(data_dir()).as_posix(),
        "size": kept.size,
        "stored": kept.stored,
        "sha256": kept.sha256,
        "file_sha256": kept.file_sha256,
    }


def written(path: Path, unpacked: str | None) -> dict[str, Any]:
    """Return a fetched file's SHA-256 and size as its log entry says them.

    They're the served bytes' (served_sha256, served_size) unless the file was unpacked
    from the encoding it was served in, which unpacked names: then they're labelled
    unpacked_sha256 and unpacked_size, so they're never taken for the bytes served.
    """
    if unpacked is None:
        return {
            "served_sha256": hashing.sha256(path),
            "served_size": path.stat().st_size,
        }
    return {
        "unpacked": unpacked,
        "unpacked_sha256": hashing.sha256(path),
        "unpacked_size": path.stat().st_size,
    }


def served(path: Path, got: net.Fetched) -> dict[str, Any]:
    """Return the file a source served, as its log entry says it.

    That is its SHA-256 and size (written), and its ETag.
    """
    return written(path, got.unpacked) | {"etag": got.etag}


def days(store: str, name: str) -> list[date]:
    """Return the days of a list's kept lists, per the store's log, oldest first."""
    found = set()
    for entry in entries(store):
        if entry.get("list") == name and entry.get("result") == "kept":
            with suppress(ValueError):
                found.add(date.fromisoformat(str(entry.get("day"))))
    return sorted(found)


def claim(folder: Path, stem: str, suffix: str, when: datetime) -> Path:
    """Claim a free name in folder for a file set aside.

    The name is stem, the UTC time to the second, then suffix.

    A second file of the same second takes -2 after the time, a third -3. The name is
    made as an empty file, which only one run can do, so two runs never take one name;
    the caller renames its file over it.
    """
    folder.mkdir(parents=True, exist_ok=True)
    named, n = f"{stem}-{at(when)}", 1
    while True:
        dest = folder / (f"{named}{suffix}" if n == 1 else f"{named}-{n}{suffix}")
        try:
            os.close(os.open(dest, os.O_WRONLY | os.O_CREAT | os.O_EXCL))
        except FileExistsError:
            n += 1
        else:
            return dest


def aside(store: str, stem: str, suffix: str, when: datetime) -> Path:
    """Claim a name in the store's aside folder for a file fetched at `when` (claim)."""
    return claim(data_dir() / store / "aside", stem, suffix, when)


def put(fresh: Path, dest: Path) -> None:
    """Rename a file over a name claimed for it; the name is let go when that fails."""
    try:
        fresh.replace(dest)
    except BaseException:
        dest.unlink(missing_ok=True)
        raise


def set_aside(store: str, fresh: Path, name: str, when: datetime) -> str:
    """Keep a file as served in the store's aside folder, named by name and fetch time.

    AllPricesToday.json.xz becomes AllPricesToday-<UTC time>.json.xz. Where it went,
    relative to the data folder.
    """
    stem, dot, rest = name.partition(".")
    dest = aside(store, stem, dot + rest, when)
    put(fresh, dest)
    return dest.relative_to(data_dir()).as_posix()


def state(
    store: str,
    name: str,
    locked: bool,
    holds: Callable[[dict[str, Any]], bool] | None = None,
) -> tuple[dict[str, Any], str]:
    """Read one of the store's state files; an empty state when there is none.

    A file saved before state files carried a version holds the data itself, and is read
    as VERSION. One that can't be read, is of another version, or doesn't hold a table
    (that holds says is right, when given) is set aside beside itself
    (riffle.common.files.set_aside), an error names it in the log, and its state starts
    again. A reader that doesn't hold the store's lock reads such a file as empty and
    leaves it for the run that does.

    Returns:
        The state, and the name a damaged file was set aside under ("" if none was).
    """
    path = data_dir() / store / name
    try:
        data = common_files.read_versioned(path, VERSION) or {}
    except Unreadable as e:
        why = e.why
    else:
        if holds is None or holds(data):
            return data, ""
        why = f"is not version {VERSION}'s {name}"
    if not locked:
        return {}, ""
    where = common_files.set_aside(path).name
    telemetry.logger("watch").error(
        "%s %s: set aside as %s, and its state started again", path, why, where
    )
    return {}, where


def save_state(store: str, name: str, data: dict[str, Any]) -> None:
    """Save one of the store's state files whole, with its version, synced."""
    common_files.write_versioned(data_dir() / store / name, VERSION, data)


def waiting(plan: cadence.Plan, what: str) -> str:
    """Say when a list not due is asked next, and when the next is expected.

    Also when it's online, if it's learned to go online after that.
    """
    # A list still learning is always due (riffle.watch.cadence).
    assert plan.expected is not None  # noqa: S101
    said = (
        f"next asked {times.shown(plan.next)}; its next {what} expected "
        f"{times.shown(plan.expected)}"
    )
    if plan.opens is not None and plan.opens > plan.expected:
        said = f"{said}, online from about {times.shown(plan.opens)}"
    return said


def learning(plan: cadence.Plan) -> str:
    """Return what a list asked because it's still learning says after its result.

    It says how many gaps it has of the ones it needs, so a list that never learns is
    seen.
    """
    return (
        f"asked at every firing until it has {lateness.LEAST_GAPS} gaps, {plan.gaps} "
        "so far"
    )


class Noted:
    """A step whose ok and warn notes end with one of its own (learning)."""

    def __init__(self, inner: Step, note: str):
        """Wrap inner, so its ok and warn notes end with note."""
        self.inner, self.note = inner, note

    def update(self, done: int, total: int | None = None) -> None:
        """Pass progress on to the inner step."""
        self.inner.update(done, total)

    def ok(self, note: str = "") -> None:
        """End the step as done, with the note after the caller's, if any."""
        self.inner.ok(f"{note}; {self.note}" if note else self.note)

    def warn(self, note: str) -> None:
        """End the step with a warning, the note after the caller's."""
        self.inner.warn(f"{note}; {self.note}")

    def fail(self, why: str) -> None:
        """Fail the step with why alone."""
        self.inner.fail(why)

    def drop(self) -> None:
        """Drop the step."""
        self.inner.drop()


def made(folder: Path) -> list[datetime]:
    """Return when each list kept in folder was made, oldest first."""
    return sorted(filter(None, map(runs.parse, runs.kept(folder))))


def again(
    store: str,
    folder: Path,
    stamp: str,
    sha256: str,
    fresh: Path,
    name: str,
    now: datetime,
    step: Step,
    said: str,
    put: Callable[[], str] | None = None,
) -> dict[str, Any]:
    """Compare a list fetched whole under a kept stamp with the one kept, and end step.

    It came whole because its ETag was lost, or changed with the list the same age;
    sha256 is the list's, which may be a file within what was served (fresh). The same:
    nothing more is kept. Different, or the kept one can't be read: the file as served
    is set aside (by put, or set_aside named by name), since it may be the only copy of
    what the source served, and the step warns. said is what the step says first.
    Returns the log entry.
    """
    entry: dict[str, Any] = {"result": "known", "made": stamp}
    if runs.matches(runs.kept(folder)[stamp], sha256):
        step.ok(f"{said}; the same as the one kept")
        return entry | {"same": True}
    where = put() if put is not None else set_aside(store, fresh, name, now)
    step.warn(f"{said}; this copy isn't the one kept: set aside as {where}")
    return entry | {"same": False, "aside": where}


class Broken(net.FetchError):
    """A file served whole that isn't what it should be.

    facts go in the check's log entry.
    """

    def __init__(self, why: str, facts: dict[str, Any]):
        """Keep why as the error's message, and facts for the check's log entry."""
        super().__init__(why)
        self.facts = facts


def broken(
    store: str,
    name: str,
    publish: str | None,
    fresh: Path,
    served: str,
    now: datetime,
    why: str,
    put: Callable[[], str] | None = None,
    unpacked: str | None = None,
) -> Broken:
    """Set aside a download that can't be kept as a list, and return the error to raise.

    It goes in the store's aside folder (by put, or set_aside named by served) unless a
    copy of the same publish is set aside already, or one the same byte for byte, so a
    file served broken for days is kept once. publish names it: its stamp, or its ETag;
    with neither, only a copy the same byte for byte isn't set aside again. unpacked
    names the encoding the file was unpacked from, if it was (written). The error
    carries its facts for the log (publish, and aside or not_kept).
    """
    facts: dict[str, Any] = {"publish": publish} | written(fresh, unpacked)
    key = "unpacked_sha256" if unpacked else "served_sha256"
    for entry in back(store):
        same = entry.get(key) == facts[key] or (
            publish is not None and entry.get("publish") == publish
        )
        if entry.get("list") == name and entry.get("aside") and same:
            was = entry["aside"]
            said = (
                f"{why}; a copy of this publish is set aside already as {was}, asked "
                "again next run"
            )
            return Broken(said, facts | {"not_kept": True})
    where = put() if put is not None else set_aside(store, fresh, served, now)
    return Broken(
        f"{why}; set aside as {where}, asked again next run", facts | {"aside": where}
    )


def broken_logged(
    store: str,
    name: str,
    publish: str | None,
    fresh: Path,
    served: str,
    now: datetime,
    why: str,
) -> Broken:
    """Run broken() for a file fetched outside a list watch (Pass), and log the check.

    A watch of lists logs each check itself; here the file's own entry is logged under
    name, so the next copy of the publish finds it.
    """
    e = broken(store, name, publish, fresh, served, now, why)
    log(
        store,
        {"at": at(now), "list": name, "result": "failed", "why": str(e)} | e.facts,
    )
    return e


# (ETags, now, step) -> the check's log entry.
Ask = Callable[[dict[str, str], datetime, Step], dict[str, Any]]


@dataclass(frozen=True)
class Listed:
    """One list a store's watch asks for.

    ask gets the ETags, the time and the step, ends the step, and returns the check's
    log entry; one that fails raises, and the step fails.
    """

    # In the log, and the ETag it's saved under.
    name: str
    # What its step is called.
    label: str
    # Where its lists are kept, by the run rule.
    folder: Path
    ask: Ask
    # What the line of lists not due counts.
    noun: str = "list"
    # When each was made, if more than folder holds.
    history: Callable[[], list[datetime]] | None = None


class Pass:
    """One run of a store's watch over its lists, holding the store's lock.

    Each list is asked when riffle.watch.cadence says it's due (from when its lists kept
    were made, its checks, and when each went online, read once and sorted by list), or
    always (the sync), and each check is logged. A list still learning says how many
    gaps it has (learning). Once the source gives no answer at all, the lists after it
    fail without asking; any other error fails only its own list's step.
    """

    def __init__(
        self,
        store: str,
        source: str,
        tracker: Tracker,
        clock: Callable[[], datetime],
        always: bool,
    ):
        """Read the store's ETags and log for a run at the clock's time."""
        self.store, self.source, self.tracker, self.clock, self.always = (
            store,
            source,
            tracker,
            clock,
            always,
        )
        self.res = Watch()
        self.tags = load_tags(store)
        self.log = read(store, clock(), keep=True)
        self.lists = by_list(self.log.entries)
        self.answering = True
        self._waiting: list[tuple[cadence.Plan, Listed]] = []
        # What each list due while learning adds, by name.
        self._learning: dict[str, str] = {}

    def due(self, item: Listed) -> bool:
        """Say whether a list is due.

        One that isn't waits for the line of lists not due.
        """
        if self.always:
            return True
        now = self.clock()
        found = self.lists.get(item.name, [])
        busy = longest(found, item.name, now, lateness.WINDOW)
        kept = item.history() if item.history else made(item.folder)
        bounds = online(found, item.name, self.log.online.get(item.name))
        plan = cadence.plan(kept, checks(found, item.name), now, busy, bounds)
        if not plan.ask:
            self.res.waiting.append(item.label)
            self._waiting.append((plan, item))
        elif plan.learning:
            self._learning[item.name] = learning(plan)
        return plan.ask

    def ask(self, item: Listed) -> dict[str, Any]:
        """Ask for a list once, on its own step; log the check and return its entry."""
        now = self.clock()
        entry: dict[str, Any] = {"at": at(now), "list": item.name}
        if not self.answering:
            why = f"not asked: {self.source} gave no answer"
            self.res.failed.append((item.label, why))
            self.tracker.step(item.label).fail(why)
            log(self.store, entry | {"result": "failed", "why": why})
            return entry | {"result": "failed"}
        step = self.tracker.step(item.label, unit="bytes")
        note = self._learning.pop(item.name, None)
        started = time.monotonic()
        try:
            entry |= item.ask(
                self.tags, now, step if note is None else Noted(step, note)
            )
        except (net.FetchError, OSError) as e:
            self.answering = not isinstance(e, net.NoAnswer)
            self.res.failed.append((item.label, str(e)))
            step.fail(str(e))
            entry |= {"result": "failed", "why": str(e)} | getattr(e, "facts", {})
        # A bug: its traceback goes to errors.log, and the next list is asked.
        except Exception as e:  # noqa: BLE001
            why = f"{failure(e)}; asked again next run"
            self.res.failed.append((item.label, why))
            step.fail(why)
            entry |= {"result": "failed", "why": why}
        else:
            if "why" in entry:
                self.res.failed.append((item.label, entry["why"]))
            sorts = {
                "kept": self.res.kept,
                "empty": self.res.empty,
                "missing": self.res.empty,
            }
            sorts.get(entry["result"], self.res.same).append(item.label)
        entry["seconds"] = round(time.monotonic() - started, 1)
        log(self.store, entry)
        self.lists.setdefault(item.name, []).append(entry)
        return entry

    def each(self, lists: Iterable[Listed]) -> None:
        """Ask for each of the lists that's due."""
        for item in lists:
            if self.due(item):
                self.ask(item)

    def said_waiting(self) -> None:
        """Say the lists not due, on one line.

        It gives how many, and the next asked, with its schedule.
        """
        if not self._waiting:
            return
        nouns: dict[str, int] = {}
        for _v, item in self._waiting:
            nouns[item.noun] = nouns.get(item.noun, 0) + 1
        plan, item = min(self._waiting, key=lambda waited: waited[0].next)
        counted = " and ".join(count(n, noun) for noun, n in nouns.items())
        which = item.label.removeprefix(f"{self.source} ")
        self.tracker.step(f"{self.source} {counted}").ok(
            f"none due; {which} {waiting(plan, item.noun)}"
        )


def many(
    store: str,
    source: str,
    lists: Iterable[Listed],
    tracker: Tracker,
    clock: Callable[[], datetime] = times.now,
    always: bool = False,
    then: Callable[[Pass], None] | None = None,
) -> Watch:
    """Run the watch of a store's lists (Pass), with the lists not due on one line.

    Then, still holding the lock, it asks whatever else the store asks once a run. The
    ETags kept are saved however the run ends. A run that finds the store's lock held
    asks nothing.
    """
    with held(store, clock) as mine:
        if not mine:
            tracker.step(source).ok("another run is asking for its lists")
            return Watch(busy=True)
        run = Pass(store, source, tracker, clock, always)
        try:
            run.each(lists)
            run.said_waiting()
            if then is not None and run.answering:
                then(run)
        finally:
            save_tags(store, run.tags)
    return run.res
