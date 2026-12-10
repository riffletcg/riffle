"""Reading the store: captures and their bytes, the attempts made, and their answers.

A capture's bytes are checked against its SHA-256 on every read, so a damaged record is
an error and never an answer. A revisit reads as the capture it points at. An answer no
capture was made of is read from the exchange log through the attempt that got it.
``View`` is what a provider sees of the store for one source: its feeds' newest bodies,
when each capture was made, and when each feed was last asked and answered.
"""

from collections.abc import Callable, Sequence
from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle.captures import log, records
from riffle.captures.index import Capture, Index
from riffle.captures.log import Attempt
from riffle.captures.places import Store, month, store, stores
from riffle.captures.records import Loaded
from riffle.captures.writing import record_files
from riffle.common import files, hashing
from riffle.common.errors import Unreadable
from riffle.sources.contract import Request
from riffle.sources.http import Exchange, Undecodable, decoded

MOST = 1 << 40
"""No kept body unpacks past this; the limit that mattered was enforced at the fetch."""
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


def load(
    capture: Capture, *, root: Path | None = None, index: Index | None = None
) -> Loaded:
    """Read a capture's record: fields, the answer's status line and headers, and bytes.

    A revisit's own status line and headers come back with the bytes of the capture it
    points at.

    Raises:
        Unreadable: The record is not there, or its bytes are not the ones its index
            line names.
    """
    held = store(files.layout(root), capture.store)
    loaded = records.load(held.warc / capture.file, capture.offset)
    if capture.kind == records.REVISIT:
        first = (index or Index.load(held, capture.source)).original(capture)
        body = records.load(held.warc / first.file, first.offset).body
        loaded = Loaded(
            loaded.kind, loaded.fields, loaded.status_line, loaded.headers, body
        )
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
    """Return a capture's bytes after content decoding; as kept if they can't decode."""
    exchange = Exchange(
        Request("GET", capture.url, ()), loaded.status_line, loaded.headers, loaded.body
    )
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
        if (feed is None or attempt.feed == feed)
        and _within(attempt.started, since, until)
    ]
    return sorted(found, key=lambda attempt: attempt.started)


def answer(attempt: Attempt, *, root: Path | None = None) -> Loaded | None:
    """Return the answer an attempt kept in the exchange log, as it came; else None.

    Raises:
        Unreadable: The exchange log cannot be read through to the answer.
    """
    if attempt.exchange is None:
        return None
    for held in stores(files.layout(root)):
        for path in record_files(
            held.exchanges(attempt.source, month(attempt.started))
        ):
            try:
                found = next(
                    (
                        seen
                        for seen in records.scan(path)
                        if seen.record == attempt.exchange
                    ),
                    None,
                )
            except records.FAILURES as e:
                raise Unreadable(
                    path, f"cannot be read through: {records.why(e)}"
                ) from e
            if found is not None:
                return records.load(path, found.offset)
    return None


class View:
    """What one store holds for one source, as a provider reads it.

    The attempt log is read a month at a time, newest first, and only as far back as an
    answer needs, so a run that asks little reads little.
    """

    def __init__(self, held: Store, index: Index, root: Path) -> None:
        """Set up the view of a store's index for its source, under a data directory."""
        self.store = held
        self.index = index
        self.root = root
        self._latest: dict[str, tuple[str, bytes]] = {}
        self._asked: dict[str, datetime] = {}
        self._checks: dict[str, list[tuple[datetime, bool]]] = {}
        self._unread = held.attempted(index.source)
        self._reached: datetime | None = None

    def latest(self, feed: str) -> bytes | None:
        """Return a feed's newest kept body after content decoding, or None."""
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

        A month of the log that has not been read yet holds the line already, and gives
        it when it is read.
        """
        if month(attempt.started) not in self._unread:
            self._take(attempt, newest=True)

    def _take(self, attempt: Attempt, newest: bool) -> None:
        checks = self._checks.setdefault(attempt.feed, [])
        checks.insert(len(checks) if newest else 0, (attempt.started, attempt.failed))
        if not attempt.failed and (newest or attempt.feed not in self._asked):
            self._asked[attempt.feed] = attempt.started

    def _back(self, far_enough: Callable[[], bool]) -> None:
        """Read older months of attempts until far enough back, or none are left."""
        while self._unread and not far_enough():
            at = self._unread.pop()
            path = self.store.attempts(self.index.source, at)
            for line in reversed(files.read_lines(path)):
                self._take(log.parse(line, path), newest=False)
            self._reached = datetime(at[0], at[1], 1, tzinfo=UTC)

    def asked(self, feed: str) -> datetime | None:
        """Return when a feed was last asked without failing; None if it never was."""
        self._back(lambda: feed in self._asked)
        return self._asked.get(feed)

    def checks(self, feed: str, now: datetime) -> list[tuple[datetime, bool]]:
        """Return a feed's attempts on record, reaching back a week at least.

        Each is (when, whether it failed).
        """
        self._back(lambda: self._reached is not None and self._reached <= now - WEEK)
        return self._checks.get(feed, [])
