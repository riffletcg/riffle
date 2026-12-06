"""Reading the store: which captures it holds, a capture's bytes, and the attempts made.

A capture's bytes are checked against its SHA-256 on every read, so a damaged record is an
error and never an answer. A revisit reads as the capture it points at. ``View`` is what a
provider sees of the store for one source: its feeds' newest bodies, when each capture was
made, and when each feed was last asked and answered.
"""

from collections.abc import Callable, Sequence
from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle.captures import log, records
from riffle.captures.index import Capture, Index
from riffle.captures.log import Attempt
from riffle.captures.places import Store, month, store, stores
from riffle.captures.records import Loaded
from riffle.common import files, hashing
from riffle.common.errors import Unreadable
from riffle.sources.contract import Request
from riffle.sources.http import Exchange, Undecodable, decoded

MOST = 1 << 40
"""No kept body unpacks past this: the limit that mattered was enforced when it was fetched."""
WEEK = timedelta(days=7)


def _within(at: datetime, since: datetime | None, until: datetime | None) -> bool:
    return (since is None or at >= since) and (until is None or at < until)


def captures(
    source: str,
    feed: str | None = None,
    since: datetime | None = None,
    until: datetime | None = None,
    *,
    root: Path | None = None,
) -> list[Capture]:
    """List a source's captures, oldest first by the source's own stamp.

    Args:
        source: The source.
        feed: One feed; every feed when not given.
        since: Leave out captures the source made before this time.
        until: Leave out captures the source made at or after this time.
        root: The data directory; the one in use when not given.
    """
    found = []
    for held in stores(files.layout(root)):
        index = Index.load(held, source)
        found += index.captures(None if feed is None else [feed])
    kept = [capture for capture in found if _within(capture.stamp, since, until)]
    return sorted(kept, key=lambda capture: (capture.stamp, capture.at))


def load(capture: Capture, *, root: Path | None = None, index: Index | None = None) -> Loaded:
    """Read a capture's record: its fields, the answer's status line and headers, and its bytes.

    A revisit's own status line and headers come back with the bytes of the capture it
    points at.

    Raises:
        Unreadable: The record is not there, or its bytes are not the ones its index line names.
    """
    held = store(files.layout(root), capture.store)
    loaded = records.load(held.warc / capture.file, capture.offset)
    if capture.kind == records.REVISIT:
        first = (index or Index.load(held, capture.source)).original(capture)
        body = records.load(held.warc / first.file, first.offset).body
        loaded = Loaded(loaded.kind, loaded.fields, loaded.status_line, loaded.headers, body)
    if hashing.sha256(loaded.body) != capture.sha256:
        raise Unreadable(
            held.warc / capture.file,
            f"is damaged: the capture of {capture.feed} at byte {capture.offset:,} "
            f"does not read back as {capture.sha256}",
        )
    return loaded


def read(capture: Capture, *, root: Path | None = None) -> bytes:
    """Return a capture's bytes as they were received, checked against its SHA-256."""
    return load(capture, root=root).body


def unpacked(capture: Capture, loaded: Loaded) -> bytes:
    """Return a capture's bytes after content decoding; as kept when they do not decode."""
    exchange = Exchange(Request("GET", capture.url, ()), loaded.status_line, loaded.headers, loaded.body)
    try:
        return decoded(exchange, MOST)
    except Undecodable:
        return loaded.body


def attempts(
    source: str,
    feed: str | None = None,
    since: datetime | None = None,
    until: datetime | None = None,
    *,
    root: Path | None = None,
) -> list[Attempt]:
    """List the attempts made on a source, oldest first by when each started."""
    found = [
        attempt
        for held in stores(files.layout(root))
        for attempt in log.read(held, source)
        if (feed is None or attempt.feed == feed) and _within(attempt.started, since, until)
    ]
    return sorted(found, key=lambda attempt: attempt.started)


class View:
    """What one store holds for one source, as a provider reads it.

    The attempt log is read a month at a time, newest first, and only as far back as an
    answer needs, so a run that asks little reads little.
    """

    def __init__(self, held: Store, index: Index, root: Path) -> None:
        self.store = held
        self.index = index
        self.root = root
        self._latest: dict[str, tuple[str, bytes]] = {}
        self._asked: dict[str, datetime] = {}
        self._checks: dict[str, list[tuple[datetime, bool]]] = {}
        self._unread = held.attempted(index.source)
        self._reached: datetime | None = None

    def latest(self, feed: str) -> bytes | None:
        """Return the newest kept body of a feed, after content decoding; None if none is kept."""
        capture = self.index.last(feed)
        if capture is None:
            return None
        cached = self._latest.get(feed)
        if cached is None or cached[0] != capture.record:
            loaded = load(capture, root=self.root, index=self.index)
            cached = self._latest[feed] = (capture.record, unpacked(capture, loaded))
        return cached[1]

    def made(self, feed: str) -> Sequence[datetime]:
        """Return the stamps of a feed's captures, oldest first."""
        return sorted(capture.stamp for capture in self.index.feeds.get(feed, ()))

    def noted(self, attempt: Attempt) -> None:
        """Take in an attempt this run has just written.

        A month of the log that has not been read yet holds the line already, and gives it
        when it is read.
        """
        if month(attempt.started) not in self._unread:
            self._take(attempt, newest=True)

    def _take(self, attempt: Attempt, newest: bool) -> None:
        checks = self._checks.setdefault(attempt.feed, [])
        checks.insert(len(checks) if newest else 0, (attempt.started, attempt.failed))
        if not attempt.failed and (newest or attempt.feed not in self._asked):
            self._asked[attempt.feed] = attempt.started

    def _back(self, far_enough: Callable[[], bool]) -> None:
        """Read older months of the attempt log until far enough back, or none are left."""
        while self._unread and not far_enough():
            at = self._unread.pop()
            path = self.store.attempts(self.index.source, at)
            for line in reversed(path.read_text(encoding="utf-8").splitlines()):
                self._take(log.parse(line, path), newest=False)
            self._reached = datetime(at[0], at[1], 1, tzinfo=UTC)

    def asked(self, feed: str) -> datetime | None:
        """Return when a feed was last asked without the attempt failing; None if it never was."""
        self._back(lambda: feed in self._asked)
        return self._asked.get(feed)

    def checks(self, feed: str, now: datetime) -> list[tuple[datetime, bool]]:
        """Return a feed's attempts on record, reaching back a week at least, as (when, whether it failed)."""
        self._back(lambda: self._reached is not None and self._reached <= now - WEEK)
        return self._checks.get(feed, [])
