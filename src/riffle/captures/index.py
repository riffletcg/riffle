"""The index of what a store holds: one CDXJ line a capture, made by cdxj-indexer.

A line is the capture's address in sort-friendly form, the second it was captured, and a
JSON object: where its record is (the file, the offset, the length), what the answer was
(the status, the type, the payload's digest), and the record's own named fields, which
make up its identity: source, feed, stamp, and SHA-256.

A month's lines are appended to its journal in the order written. Once the month is over
the same lines are written sorted beside it, the form outside tools expect. The journal
stays the record of the order, and the sorted file is always the journal's lines sorted.

Lines are made in one place, ``lines``, by reading the records back from their file, so
an index line never says anything its record does not.
"""

import json
import warnings
from collections.abc import Iterable
from dataclasses import dataclass, field
from datetime import datetime
from io import StringIO
from pathlib import Path
from typing import Any

from riffle.captures import records
from riffle.captures.places import Month, Store
from riffle.common import files, times
from riffle.common.errors import Unreadable

with warnings.catch_warnings():
    # The indexer's dependencies still write patterns with invalid escapes and call a
    # deprecated clock as they are imported.
    warnings.simplefilter("ignore", SyntaxWarning)
    warnings.simplefilter("ignore", DeprecationWarning)
    from cdxj_indexer.main import CDXJIndexer

FIELDS = ",".join(
    (
        "riffle-source",
        "riffle-feed",
        "riffle-stamp",
        "riffle-stamp-basis",
        "riffle-capturer",
        "riffle-conversion",
        "warc-type",
        "warc-record-id",
        "warc-date",
        "warc-refers-to",
    )
)


@dataclass(frozen=True)
class Capture:
    """One kept capture, as its index line describes it."""

    store: str
    source: str
    feed: str
    stamp: datetime
    """When the source made it, by the source's own clock."""
    basis: str
    """Where the stamp was read; ``fetched`` when the fetch time stands in."""
    sha256: str
    at: datetime
    """When it was captured."""
    kind: str
    """The record's type: response, revisit, resource, or conversion."""
    url: str
    status: int | None
    mime: str
    capturer: str
    record: str
    """The record's id."""
    refers_to: str
    """The id of the record that holds a revisit's bytes; empty for any other capture."""
    conversion: str
    file: str
    """The record's file, as a path under the store's ``warc`` folder."""
    offset: int
    length: int

    @property
    def identity(self) -> tuple[str, str, datetime, str]:
        """Return what names the capture wherever the store is moved: source, feed, stamp, SHA-256."""
        return self.source, self.feed, self.stamp, self.sha256

    @property
    def end(self) -> int:
        return self.offset + self.length


def parse(line: str, store: str, where: Path | str = "an index") -> Capture:
    """Read one index line.

    Raises:
        Unreadable: The line is not an index line of this store's form.
    """
    try:
        _key, _second, block = line.split(" ", 2)
        entry: dict[str, Any] = json.loads(block)
        status = entry.get("status")
        return Capture(
            store=store,
            source=entry["riffle-source"],
            feed=entry["riffle-feed"],
            stamp=times.parse(entry["riffle-stamp"]),
            basis=entry.get("riffle-stamp-basis", ""),
            sha256=entry["digest"].removeprefix(records.SHA256),
            at=times.parse(entry["warc-date"]),
            kind=entry["warc-type"],
            url=entry.get("url", ""),
            status=int(status) if status and status.isdigit() else None,
            mime=entry.get("mime", ""),
            capturer=entry.get("riffle-capturer", ""),
            record=entry["warc-record-id"],
            refers_to=entry.get("warc-refers-to", ""),
            conversion=entry.get("riffle-conversion", ""),
            file=entry["filename"],
            offset=int(entry["offset"]),
            length=int(entry["length"]),
        )
    except (KeyError, TypeError, ValueError) as e:
        raise Unreadable(where, f"holds a line that is not an index line ({e!r})") from e


def lines(store: Store, path: Path, start: int = 0, end: int | None = None) -> list[str]:
    """Return the index line of each capture in a record file, from one offset to another."""
    out = StringIO()
    with path.open("rb") as f:
        f.seek(start)
        indexer = CDXJIndexer(
            out,
            [],
            fields=FIELDS,
            records=",".join(records.CAPTURES),
            filename=path.relative_to(store.warc).as_posix(),
        )
        indexer.process_one(records._Upto(f, end), out, path.name)
    return out.getvalue().splitlines()


def read_lines(path: Path) -> list[str]:
    """Return an index file's lines; none when the file is not there."""
    try:
        return path.read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        return []
    except (OSError, UnicodeDecodeError) as e:
        raise Unreadable(path, f"cannot be read ({e})") from e


def write_sorted(store: Store, source: str, at: Month) -> bool:
    """Write a month's sorted index from its journal; say whether the file changed."""
    wanted = "".join(line + "\n" for line in sorted(read_lines(store.journal(source, at))))
    path = store.sorted(source, at)
    if path.exists() and path.read_text(encoding="utf-8") == wanted:
        return False
    files.atomic_write(path, wanted)
    return True


@dataclass
class Index:
    """Everything one store holds for one source, read once and kept in step with what is written."""

    store: Store
    source: str
    feeds: dict[str, list[Capture]] = field(default_factory=dict)
    """Each feed's captures, oldest first by when they were captured."""
    by_record: dict[str, Capture] = field(default_factory=dict)
    ends: dict[str, int] = field(default_factory=dict)
    """For each record file, where its last indexed record ends."""
    _made: dict[tuple[str, datetime, str], Capture] = field(default_factory=dict)

    @classmethod
    def load(cls, store: Store, source: str) -> "Index":
        """Read every month's index lines of a source."""
        index = cls(store, source)
        for at in store.indexed(source):
            path = store.journal(source, at)
            for line in read_lines(path):
                index.add(parse(line, store.name, path))
        for kept in index.feeds.values():
            kept.sort(key=lambda capture: capture.at)
        return index

    def add(self, capture: Capture) -> None:
        """Take in a capture at the end of its feed."""
        self.feeds.setdefault(capture.feed, []).append(capture)
        self.by_record[capture.record] = capture
        self.ends[capture.file] = max(self.ends.get(capture.file, 0), capture.end)
        self._made[capture.feed, capture.at, capture.sha256] = capture

    def insert(self, capture: Capture) -> None:
        """Take in a capture of any age, keeping its feed oldest first."""
        self.add(capture)
        self.feeds[capture.feed].sort(key=lambda kept: kept.at)

    def captures(self, feeds: Iterable[str] | None = None) -> list[Capture]:
        """Return the captures of the feeds named, or of every feed."""
        names = self.feeds if feeds is None else feeds
        return [capture for name in names for capture in self.feeds.get(name, ())]

    def last(self, feed: str, by: datetime | None = None) -> Capture | None:
        """Return a feed's newest capture, or its newest made no later than a time."""
        kept = self.feeds.get(feed, ())
        return next((capture for capture in reversed(kept) if by is None or capture.at <= by), None)

    def original(self, capture: Capture) -> Capture:
        """Return the capture that holds a capture's bytes: itself, unless it is a revisit.

        Raises:
            Unreadable: A revisit points at a record the index does not hold.
        """
        if capture.kind != records.REVISIT:
            return capture
        try:
            return self.by_record[capture.refers_to]
        except KeyError:
            raise Unreadable(
                self.store.warc / capture.file,
                f"holds a revisit of {capture.feed} that points at {capture.refers_to or 'nothing'}, "
                "which the index does not hold",
            ) from None

    def same(self, feed: str, at: datetime, sha256: str) -> Capture | None:
        """Return the capture of a feed made at that instant with those bytes, if one is kept."""
        return self._made.get((feed, at, sha256))

    def digests(self) -> dict[str, str]:
        """Return each feed's last capture's SHA-256."""
        return {feed: kept[-1].sha256 for feed, kept in self.feeds.items() if kept}
