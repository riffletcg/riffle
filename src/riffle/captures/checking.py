"""Checking the store against itself: each record, index line, and attempt line.

A check reads each record file and exchange log file through and verifies every record's
digests, makes each record file's index lines again and compares them with the
journal's, and follows every pointer: an index line to its record, a revisit to its
capture, an attempt line to its record and to its answer, a sorted index to its journal.
It changes nothing. What it finds is listed, each finding with a kind a program can
match on and a sentence a person can read.

A repair is the one writer's: under the source's lock it gives an index line to a whole
record that has none, moves a broken end of a file aside, and sorts an index again. A
record that fails its digest, a line whose record is gone, and a store of another layout
are never repaired, since putting them right would mean guessing or deleting.
"""

from collections.abc import Container, Iterator
from contextlib import suppress
from dataclasses import dataclass, field, replace
from pathlib import Path

from riffle.captures import index, log, records
from riffle.captures.index import Capture
from riffle.captures.places import LAYOUT_VERSION, Store, stores
from riffle.captures.writing import Writer, record_files
from riffle.common import files, times
from riffle.common.errors import Unreadable
from riffle.common.files import Layout

UNINDEXED = "unindexed"
"""A whole record with no index line: a run stopped between writing the two."""
TORN = "torn"
"""Bytes ending a record file or an exchange log file that are not a whole record."""
DAMAGED = "damaged"
"""A record that does not match its own digests."""
LOST = "lost"
"""An index line whose record is not where it says, or not the record it describes."""
UNSORTED = "unsorted"
"""A sorted index that is not its journal in sorted order."""
DANGLING = "dangling"
"""A revisit or attempt line pointing at a record the index or exchange log lacks."""
UNREADABLE = "unreadable"
"""An index or attempt file with a line that cannot be read."""
LAYOUT = "layout"
"""A store that does not say it is of the layout this code writes."""

REPAIRER = "fsck"
"""The name a repair opens the writer under; it writes no record, so none bears it."""


@dataclass(frozen=True)
class Finding:
    """One thing wrong: its store and source, its kind, its file, and what it is."""

    store: str
    source: str
    kind: str
    file: str
    detail: str
    repaired: bool = False

    def __str__(self) -> str:
        """Say where the finding is and what it is, for a person."""
        return f"{self.store}/{self.file}: {self.detail}" + (
            " (repaired)" if self.repaired else ""
        )


@dataclass
class Report:
    """What a check read, and what it found."""

    files: int = 0
    """Record files read."""
    records: int = 0
    """Records read from them."""
    captures: int = 0
    attempts: int = 0
    exchanges: int = 0
    """Answers read from the exchange log."""
    findings: list[Finding] = field(default_factory=list)

    @property
    def open(self) -> list[Finding]:
        """Return the findings that are still so."""
        return [finding for finding in self.findings if not finding.repaired]

    @property
    def ok(self) -> bool:
        """Say whether nothing is wrong that is still so."""
        return not self.open


class _Check:
    """One source's part of one store, checked."""

    def __init__(self, held: Store, source: str, report: Report) -> None:
        self.store = held
        self.source = source
        self.report = report
        self.known: dict[str, Capture] = {}
        self.answers: set[str] = set()

    def found(self, kind: str, path: Path, detail: str) -> None:
        """Note one finding in a file of this store."""
        name = path.relative_to(self.store.root).as_posix()
        self.report.findings.append(
            Finding(self.store.name, self.source, kind, name, detail)
        )

    def lines(self) -> dict[str, list[tuple[str, Capture]]]:
        """Read every journal, and return its lines by the record file each names."""
        named: dict[str, list[tuple[str, Capture]]] = {}
        for at in self.store.indexed(self.source):
            journal = self.store.journal(self.source, at)
            try:
                written = files.read_lines(journal)
                for line in written:
                    capture = index.parse(line, self.store.name, journal)
                    self.known[capture.record] = capture
                    named.setdefault(capture.file, []).append((line, capture))
            except Unreadable as e:
                self.found(UNREADABLE, journal, e.why)
                written = []
            ordered = self.store.sorted(self.source, at)
            if ordered.exists() and files.read_lines(ordered) != sorted(written):
                self.found(UNSORTED, ordered, "is not its journal in sorted order")
        self.report.captures += len(self.known)
        return named

    def _scan(self, path: Path, start: int, end: int) -> list[records.Seen] | None:
        """Read records between two offsets against their digests; None if unreadable.

        Every record that fails a digest, and bytes that cannot be read, are findings.
        """
        try:
            seen = list(records.scan(path, start, end))
        except records.FAILURES as e:
            self.found(
                DAMAGED,
                path,
                f"bytes {start:,} to {end:,} cannot be read: {records.why(e)}",
            )
            return None
        for one in seen:
            for problem in one.problems:
                self.found(
                    DAMAGED,
                    path,
                    f"the {one.kind} record at byte {one.offset:,}: {problem}",
                )
        return seen

    def _sound(self, path: Path, start: int, end: int) -> bool:
        """Say whether every record between two offsets reads true to its digests."""
        seen = self._scan(path, start, end)
        if seen is None:
            return False
        self.report.records += len(seen)
        return not any(one.problems for one in seen)

    def _torn(self, path: Path, torn: int) -> None:
        size = path.stat().st_size
        self.found(
            TORN,
            path,
            f"the {size - torn:,} bytes after byte {torn:,} are not a whole record",
        )

    def file(self, path: Path, indexed: list[tuple[str, Capture]]) -> None:
        """Check a record file: each indexed record alone, then what follows the last.

        Each record is read from its own offset, so damage to one hides no other.
        """
        self.report.files += 1
        reached = 0
        for line, capture in sorted(indexed, key=lambda entry: entry[1].offset):
            if capture.offset > reached:
                # What lies between two captures is the request that asked for the
                # second.
                self._sound(path, reached, capture.offset)
            if self._sound(path, capture.offset, capture.end) and index.lines(
                self.store, path, capture.offset, capture.end
            ) != [line]:
                self._lost(capture, path, "is not the record there")
            reached = max(reached, capture.end)
        whole, torn = records.members(path, reached)
        if whole:
            end = sum(whole[-1])
            self._sound(path, reached, end)
            for line in index.lines(self.store, path, reached, end):
                capture = index.parse(line, self.store.name, path)
                self.found(
                    UNINDEXED,
                    path,
                    f"the record of {capture.feed} at byte {capture.offset:,} has no "
                    "index line",
                )
        if torn is not None:
            self._torn(path, torn)

    def exchanges(self) -> None:
        """Check each exchange log: each record's digests, and what follows the last."""
        for at in self.store.exchanged(self.source):
            for path in record_files(self.store.exchanges(self.source, at)):
                whole, torn = records.members(path)
                seen = self._scan(path, 0, sum(whole[-1])) if whole else []
                answers = {
                    one.record for one in seen or () if one.kind == records.RESPONSE
                }
                self.answers |= answers
                self.report.exchanges += len(answers)
                if torn is not None:
                    self._torn(path, torn)

    def records(self, named: dict[str, list[tuple[str, Capture]]]) -> None:
        """Check every record file, and every index line naming a missing file."""
        for at in self.store.recorded(self.source):
            for path in record_files(self.store.warcs(self.source, at)):
                self.file(
                    path, named.pop(path.relative_to(self.store.warc).as_posix(), [])
                )
        for name, indexed in sorted(named.items()):
            for _line, capture in indexed:
                self._lost(
                    capture, self.store.warc / name, "names a file that is not there"
                )

    def _lost(self, capture: Capture, path: Path, why: str) -> None:
        self.found(
            LOST,
            path,
            f"the index line for {capture.feed} at byte {capture.offset:,} {why}",
        )

    def pointers(self) -> None:
        """Follow every revisit to its capture.

        Follow every attempt line to its record and its answer.
        """
        for capture in self.known.values():
            if capture.kind == records.REVISIT:
                first = self.known.get(capture.refers_to)
                if first is None or first.sha256 != capture.sha256:
                    self.found(
                        DANGLING,
                        self.store.warc / capture.file,
                        f"the revisit of {capture.feed} at byte {capture.offset:,} "
                        f"points at {capture.refers_to or 'nothing'}, which is not a "
                        "capture of the same bytes",
                    )
        for at in self.store.attempted(self.source):
            path = self.store.attempts(self.source, at)
            try:
                for line in files.read_lines(path):
                    attempt = log.parse(line, path)
                    self.report.attempts += 1
                    pointers: tuple[
                        tuple[str | None, Container[str], str, str], ...
                    ] = (
                        (attempt.record, self.known, "the record", "the index"),
                        (
                            attempt.exchange,
                            self.answers,
                            "the answer",
                            "the exchange log",
                        ),
                    )
                    for named, held, what, where in pointers:
                        if named is not None and named not in held:
                            self.found(
                                DANGLING,
                                path,
                                f"the attempt on {attempt.feed} started "
                                f"{times.stamp(attempt.started)} names {what} {named}, "
                                f"which {where} does not hold",
                            )
            except Unreadable as e:
                self.found(UNREADABLE, path, e.why)

    def run(self) -> None:
        """Check the source's part of the store, every pointer last."""
        named = self.lines()
        self.records(named)
        self.exchanges()
        self.pointers()


def _parts(layout: Layout, source: str | None) -> Iterator[tuple[Store, str]]:
    for held in stores(layout):
        for name in held.sources():
            if source is None or name == source:
                yield held, name


def _check(layout: Layout, source: str | None) -> Report:
    report = Report()
    for held in stores(layout):
        if held.version.exists():
            version = held.version.read_text(encoding="utf-8").strip()
            if version != LAYOUT_VERSION:
                detail = (
                    f"says the store is layout {version!r}; this code reads and "
                    f"writes {LAYOUT_VERSION}"
                )
                report.findings.append(
                    Finding(held.name, "", LAYOUT, held.version.name, detail)
                )
    for held, name in _parts(layout, source):
        _Check(held, name, report).run()
    return report


def fsck(
    *, root: Path | None = None, source: str | None = None, repair: bool = False
) -> Report:
    """Check the three stores against themselves; repair what a crash leaves when asked.

    Args:
        root: The data directory; the one in use when not given.
        source: Check one source; every source when not given.
        repair: Put right the findings that can be put right without guessing or
            deleting.

    Returns:
        What was read and every finding, those repaired marked so.

    Raises:
        Locked: A repair was asked for while another run is writing one of the sources.
    """
    layout = files.layout(root)
    report = _check(layout, source)
    if not repair or report.ok:
        return report
    for held, name in _parts(layout, source):
        if any(
            (finding.store, finding.source) == (held.name, name)
            for finding in report.findings
        ):
            # A store the writer will not open is left as it is, and its findings stand.
            with (
                suppress(Unreadable),
                Writer(layout, name, held.name, REPAIRER) as writer,
            ):
                writer.repair()
    after = _check(layout, source)
    left = set(after.findings)
    after.findings += [
        replace(finding, repaired=True)
        for finding in report.findings
        if finding not in left
    ]
    return after
