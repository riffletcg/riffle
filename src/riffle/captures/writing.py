"""The one writer: every record, index line, and attempt line of a store passes here.

A writer is opened for one source and holds that source's lock until it is closed, so
two runs never write one source at once; a run that finds the lock held stops. Whoever
writes (the collect loop, the reader of recorded exchanges, the migration, a person
adding a file) says who they are, and that name is on every record and attempt line.

A capture is written in this order: its records are appended to the month's open file
and synced to disk, read back from the file, checked against the body's SHA-256, and
only then given a line in the month's journal. A crash between the two leaves a record
without a line, which the next writer to open the file finds and indexes; a crash inside
the first leaves a broken end, which is moved beside the file and cut off. Nothing else
in a record file ever changes: a file takes records until it is full, and then a new one
is started.

A fetch whose body is the feed's last capture again is written as a revisit, which
points at that capture and holds no second copy. The writer decides that from the index,
whatever the caller believed. A writer opened to replay a record of the past writes each
capture and attempt at most once, however often it is run.

An answer that keeps no capture (an error with its body, a throttle, a 304, an answer
cut short) is written whole, with its request, to the exchange log: record files of
their own beside the captures', which no index line names and the attempt line points
at.
"""

import itertools
import os
from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import replace
from datetime import datetime
from pathlib import Path
from types import TracebackType
from typing import NamedTuple, Self

from riffle.captures import index, log, records
from riffle.captures.index import Capture, Index
from riffle.captures.log import Attempt
from riffle.captures.places import LAYOUT_VERSION, Month, Store, month, store
from riffle.captures.records import Draft
from riffle.common import files, hashing, locks, times
from riffle.common.errors import Unreadable
from riffle.common.files import Layout
from riffle.sources.contract import KEEPS, Fetched, Outcome, Stamp

COLLECTOR = "collector"
"""The collect loop, on the machine that runs it."""
RECORDER = "recorder"
"""Another collector, whose recorded exchanges were read in."""
MIGRATION = "migration"
OWNER = "owner"
"""A person, handing over a file."""

SIZE = 1 << 30
"""A record file takes records until it is this large."""
LOG_SIZE = 64 << 20
"""An exchange log file takes records until it is this large. A writer reads the last
one through before it first appends to it, so it is kept far smaller than a record
file."""
SUFFIX = ".warc.gz"


class Written(NamedTuple):
    """A capture, and whether this call wrote it or found it already kept."""

    capture: Capture
    fresh: bool


class Recorded(NamedTuple):
    """What recording an exchange came to: its attempt, and its capture if any."""

    attempt: Attempt
    capture: Capture | None
    fresh: bool
    """Whether the attempt line was written now; a replay finds one already there."""


def serial(path: Path) -> int:
    """Return a record file's number within its month."""
    return int(path.name.removesuffix(SUFFIX).rsplit("-", 1)[1])


def record_files(folder: Path) -> list[Path]:
    """List a month's record files in the order they were started."""
    return sorted(folder.glob(f"*{SUFFIX}"), key=serial)


def mend(held: Store, known: Index, path: Path, now: datetime) -> list[str]:
    """Mend the end of a record file a crash left behind, and say what was done.

    Whole records past the last indexed one get their index lines. Anything after the
    last whole record is not a record: it is moved to a file beside this one and cut
    off.
    """
    name = path.relative_to(held.warc).as_posix()
    end, size = known.ends.get(name, 0), path.stat().st_size
    if size == end:
        return []
    if size < end:
        return [f"{name} is {size:,} bytes, short of the {end:,} its index lines reach"]
    notes = []
    whole, broken = records.members(path, end)
    if whole:
        for line in index.lines(held, path, end, sum(whole[-1])):
            capture = index.parse(line, held.name, path)
            if capture.record not in known.by_record:
                files.append_line(held.journal(known.source, month(capture.at)), line)
                known.insert(capture)
                notes.append(
                    f"{name}: the record of {capture.feed} at byte {capture.offset:,} "
                    "had no index line, and has one now"
                )
    if broken is not None:
        notes.append(_cut(name, path, broken, now))
    return notes


def mend_log(held: Store, path: Path, now: datetime) -> list[str]:
    """Mend the end of an exchange log file a crash left torn, and say what was done."""
    _whole, broken = records.members(path)
    return (
        []
        if broken is None
        else [_cut(path.relative_to(held.root).as_posix(), path, broken, now)]
    )


def _cut(name: str, path: Path, broken: int, now: datetime) -> str:
    size = path.stat().st_size
    moved = aside(path, broken, now)
    return (
        f"{name}: the {size - broken:,} bytes after byte {broken:,} are not a whole "
        f"record; they were moved to {moved.name}"
    )


def _claimed(path: Path) -> bool:
    """Create an empty file unless one is there; say whether this call created it."""
    try:
        os.close(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL))
    except FileExistsError:
        return False
    return True


def aside(path: Path, start: int, now: datetime) -> Path:
    """Move a file's tail from an offset to a new file beside it; return the new file.

    The new file is named for the time, with a count after it when that name is taken,
    and is claimed before it is written, so bytes set aside twice in one second are both
    kept. They are on disk before the file is cut.
    """
    stem = f"{path.name}.torn-{times.compact(now)}"
    names = (stem + (f"-{number}" if number else "") for number in itertools.count())
    target = next(
        path.with_name(name) for name in names if _claimed(path.with_name(name))
    )
    with path.open("r+b") as f:
        f.seek(start)
        files.atomic_write(target, f.read())
        f.truncate(start)
        os.fsync(f.fileno())
    return target


class Writer:
    """Writes one source's captures and attempts to a store, under the source's lock."""

    def __init__(
        self,
        layout: Layout,
        source: str,
        into: str,
        capturer: str,
        *,
        replay: bool = False,
        size: int = SIZE,
    ) -> None:
        """Set up a writer; nothing is locked or read until it is entered.

        Args:
            layout: The data directory.
            source: The source whose captures are written.
            into: The store's name.
            capturer: Who is writing.
            replay: Write each capture and attempt at most once, however often it is
                handed over.
            size: How large a record file grows before a new one is started.
        """
        self.layout = layout
        self.source = source
        self.store = store(layout, into)
        self.capturer = capturer
        self.replay = replay
        self.size = size
        self.notes: list[str] = []
        """What was found and put right on the way, a line each."""
        self.index = Index(self.store, source)
        self._held = ExitStack()
        self._mended: set[Path] = set()
        self._touched: set[Month] = set()
        self._attempted: dict[Month, set[tuple[str, datetime, str]]] = {}

    def __enter__(self) -> Self:
        """Take the source's lock and read what the store holds for it.

        Raises:
            Locked: Another run is writing this source.
            Unreadable: The store is of another layout, or its index cannot be read.
        """
        self._held.enter_context(locks.lock(self.layout.state(self.source) / "lock"))
        try:
            version = self.store.version
            if not version.exists():
                files.atomic_write(version, LAYOUT_VERSION + "\n")
            elif version.read_text(encoding="utf-8").strip() != LAYOUT_VERSION:
                raise Unreadable(
                    version,
                    f"is not layout {LAYOUT_VERSION}, the one this Riffle writes",
                )
            self.index = Index.load(self.store, self.source)
        except BaseException:
            self._held.close()
            raise
        return self

    def __exit__(
        self,
        kind: type[BaseException] | None,
        error: BaseException | None,
        trace: TracebackType | None,
    ) -> None:
        """Write the sorted index of each month that is over, and let the lock go."""
        try:
            if error is None:
                now = month(times.now())
                for at in self.store.indexed(self.source):
                    if at < now and (
                        at in self._touched
                        or not self.store.sorted(self.source, at).exists()
                    ):
                        index.write_sorted(self.store, self.source, at)
        finally:
            self._held.close()

    def _mend(self, path: Path) -> None:
        if path not in self._mended:
            self._mended.add(path)
            now = times.now()
            if path.is_relative_to(self.store.warc):
                self.notes += mend(self.store, self.index, path, now)
            else:
                self.notes += mend_log(self.store, path, now)

    def repair(self) -> list[str]:
        """Mend what a crash can leave in the source's files, and say what was done.

        Every record file is mended, and a sorted index that is not its journal sorted
        is written again. What cannot be put right without losing something is left as
        it is.
        """
        before = len(self.notes)
        folders = [
            self.store.warcs(self.source, at) for at in self.store.recorded(self.source)
        ]
        folders += [
            self.store.exchanges(self.source, at)
            for at in self.store.exchanged(self.source)
        ]
        for folder in folders:
            for path in record_files(folder):
                self._mend(path)
        for at in self.store.indexed(self.source):
            path = self.store.sorted(self.source, at)
            if path.exists() and index.write_sorted(self.store, self.source, at):
                name = path.relative_to(self.store.root).as_posix()
                self.notes.append(
                    f"{name} was not its journal in sorted order, and is now"
                )
        return self.notes[before:]

    def _next(self, folder: Path, at: datetime, takes: Callable[[Path], bool]) -> Path:
        """Return the file of a folder that a record made at a time is appended to.

        It is the folder's last file, mended first, while that file takes more; else a
        new one.
        """
        started = record_files(folder)
        if started:
            last = started[-1]
            self._mend(last)
            if takes(last):
                return last
        number = serial(started[-1]) + 1 if started else 0
        return folder / f"{self.source}-{times.compact(at)}-{number}{SUFFIX}"

    def _file(self, at: datetime) -> Path:
        """Return the record file a capture made at a time is appended to."""

        def takes(last: Path) -> bool:
            end = self.index.ends.get(last.relative_to(self.store.warc).as_posix(), 0)
            return end <= last.stat().st_size < self.size

        return self._next(self.store.warcs(self.source, month(at)), at, takes)

    @staticmethod
    def _append(path: Path, draft: Draft, sha256: str) -> tuple[int, str]:
        """Append a draft's records to a file and sync it.

        The return is where they start and the record's id.
        """
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("ab") as f:
            start = f.tell()
            record = records.append(f, draft, sha256)
            f.flush()
            os.fsync(f.fileno())
        return start, record

    def _answer(self, draft: Draft) -> str:
        """Append an answer no capture is made of to the exchange log.

        The record's id is returned.
        """
        folder = self.store.exchanges(self.source, month(draft.at))
        path = self._next(folder, draft.at, lambda last: last.stat().st_size < LOG_SIZE)
        return self._append(path, draft, hashing.sha256(draft.body))[1]

    def _keep(self, draft: Draft) -> Written:
        sha256 = hashing.sha256(draft.body)
        # Finding the file mends it first, so a record a crash left unindexed is known
        # by now.
        path = self._file(draft.at)
        if self.replay:
            again = self.index.same(draft.feed, draft.at, sha256)
            if again is not None:
                return Written(again, False)
        if draft.kind == records.RESPONSE:
            last = self.index.last(draft.feed, draft.at)
            if last is not None and last.sha256 == sha256:
                first = self.index.original(last)
                draft = replace(
                    draft,
                    kind=records.REVISIT,
                    refers_to=first.record,
                    refers_to_url=first.url,
                    refers_to_date=times.stamp(first.at),
                )
        start, _record = self._append(path, draft, sha256)
        lines = index.lines(self.store, path, start)
        if len(lines) != 1:
            raise Unreadable(
                path,
                f"holds {len(lines)} captures past byte {start:,}, where one was "
                "written",
            )
        capture = index.parse(lines[0], self.store.name, path)
        if hashing.sha256(self._bytes(capture, path)) != sha256:
            raise Unreadable(
                path,
                f"does not read back at byte {capture.offset:,} as the bytes written",
            )
        files.append_line(self.store.journal(self.source, month(capture.at)), lines[0])
        self._touched.add(month(capture.at))
        self.index.insert(capture)
        return Written(capture, True)

    def _bytes(self, capture: Capture, path: Path) -> bytes:
        first = self.index.original(capture)
        if first is capture:
            return records.load(path, capture.offset).body
        return records.load(self.store.warc / first.file, first.offset).body

    def exchange(
        self,
        feed: str,
        fetched: Fetched,
        started: datetime,
        finished: datetime,
        due: datetime | None = None,
        detail: str = "",
    ) -> Recorded:
        """Record an exchange: its capture or else answer, and its attempt line always.

        Args:
            feed: The feed that was asked.
            fetched: The whole exchange and what it came to.
            started: When the asking started; a capture is dated by it.
            finished: When the answer had come.
            due: When the feed was due, where a cadence said.
            detail: What to say on the attempt line in place of the exchange's own
                detail.

        Returns:
            The attempt as written, and the capture when the outcome was one that keeps.
        """
        body = fetched.body
        outcome = fetched.outcome
        draft = Draft(
            kind=records.RESPONSE,
            source=self.source,
            feed=feed,
            stamp=fetched.stamp,
            at=started,
            url=fetched.request.url,
            body=body or b"",
            capturer=self.capturer,
            request=fetched.request,
            status_line=fetched.status_line,
            headers=fetched.headers,
        )
        capture = None
        if outcome in KEEPS:
            capture = self._keep(draft).capture
            outcome = (
                Outcome.UNCHANGED if capture.kind == records.REVISIT else Outcome.LIST
            )
        attempt = Attempt(
            source=self.source,
            feed=feed,
            started=started,
            finished=finished,
            outcome=outcome.value,
            capturer=self.capturer,
            status=fetched.status,
            bytes=None if body is None else len(body),
            sha256=None if body is None else hashing.sha256(body),
            due=due,
            not_before=fetched.not_before,
            record=None if capture is None else capture.record,
            url=fetched.request.url,
            detail=detail or fetched.detail,
        )
        if (
            capture is None
            and fetched.status_line is not None
            and not self._seen(attempt)
        ):
            attempt = replace(
                attempt, exchange=self._answer(replace(draft, note=outcome.value))
            )
        return Recorded(attempt, capture, self.attempt(attempt))

    def resource(
        self,
        feed: str,
        url: str,
        body: bytes,
        stamp: Stamp,
        at: datetime,
        mime: str = "application/octet-stream",
        note: str = "",
    ) -> Written:
        """Keep bytes as given or served, where no exchange was kept with them."""
        return self._keep(
            Draft(
                records.RESOURCE,
                self.source,
                feed,
                stamp,
                at,
                url,
                body,
                self.capturer,
                mime=mime,
                note=note,
            )
        )

    def conversion(
        self,
        feed: str,
        url: str,
        body: bytes,
        stamp: Stamp,
        at: datetime,
        what: str,
        mime: str = "application/octet-stream",
        refers_to: str = "",
    ) -> Written:
        """Keep bytes not as received that are the only copy left.

        The capture says what was done to what.
        """
        draft = Draft(
            records.CONVERSION,
            self.source,
            feed,
            stamp,
            at,
            url,
            body,
            self.capturer,
            mime=mime,
        )
        return self._keep(replace(draft, conversion=what, refers_to=refers_to))

    def _seen(self, attempt: Attempt) -> bool:
        """Say whether a replay finds the attempt on record; never without a replay."""
        if not self.replay:
            return False
        at = month(attempt.started)
        if at not in self._attempted:
            lines = files.read_lines(self.store.attempts(self.source, at))
            self._attempted[at] = {_key(seen) for seen in map(log.parse, lines)}
        return _key(attempt) in self._attempted[at]

    def attempt(self, attempt: Attempt) -> bool:
        """Append an attempt line, and say whether it was written.

        A replay writes it once only.
        """
        if self._seen(attempt):
            return False
        if self.replay:
            self._attempted[month(attempt.started)].add(_key(attempt))
        log.append(self.store, attempt)
        return True


def _key(attempt: Attempt) -> tuple[str, datetime, str]:
    """Return what tells attempts apart when a record of the past is read in again."""
    return attempt.feed, attempt.started, attempt.outcome
