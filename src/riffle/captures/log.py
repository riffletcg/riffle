"""The attempt log: one line for every time a source was asked, whatever came of it.

The record format has no record for a fetch that failed, so this log is Riffle's own. A
line says which feed was asked, when the asking started and finished, the outcome, the
status and the size and SHA-256 of what came back, when the feed was due, any time the
source asked not to be asked before, the record that was written, if one was, the answer
kept in the exchange log when no capture was made of it, and who did the asking. Lines
are appended to one file a source and month, by the month the attempt started in, and
never changed.
"""

import json
from collections.abc import Iterator
from dataclasses import dataclass
from datetime import datetime
from typing import Any

from riffle.captures.places import Store, month
from riffle.common import files, times
from riffle.common.errors import Unreadable
from riffle.sources.contract import FAILURES


@dataclass(frozen=True)
class Attempt:
    """One asking of one feed."""

    source: str
    feed: str
    started: datetime
    finished: datetime
    outcome: str
    capturer: str
    status: int | None = None
    bytes: int | None = None
    sha256: str | None = None
    due: datetime | None = None
    not_before: datetime | None = None
    record: str | None = None
    """The id of the capture's record written for it, when one was."""
    exchange: str | None = None
    """The exchange log's record id for an answer with no capture, when one came."""
    url: str = ""
    detail: str = ""
    """What was missing or went wrong, or where the line came from, for a person."""

    @property
    def failed(self) -> bool:
        """Say if the attempt failed: a pause asked for, no answer, or part of one."""
        return self.outcome in FAILURES

    def line(self) -> str:
        """Write the attempt as its line of the log."""
        return json.dumps(
            {
                "source": self.source,
                "feed": self.feed,
                "started": times.stamp(self.started),
                "finished": times.stamp(self.finished),
                "outcome": self.outcome,
                "status": self.status,
                "bytes": self.bytes,
                "sha256": self.sha256,
                "due": times.stamp_optional(self.due),
                "not_before": times.stamp_optional(self.not_before),
                "record": self.record,
                "exchange": self.exchange,
                "capturer": self.capturer,
                "url": self.url,
                "detail": self.detail,
            },
            ensure_ascii=False,
        )


def parse(line: str, where: object = "an attempt log") -> Attempt:
    """Read one line of the log.

    Raises:
        Unreadable: The line is not an attempt.
    """
    try:
        entry: dict[str, Any] = json.loads(line)
        return Attempt(
            source=entry["source"],
            feed=entry["feed"],
            started=times.parse(entry["started"]),
            finished=times.parse(entry["finished"]),
            outcome=entry["outcome"],
            capturer=entry["capturer"],
            status=entry["status"],
            bytes=entry["bytes"],
            sha256=entry["sha256"],
            due=times.parse_optional(entry["due"]),
            not_before=times.parse_optional(entry["not_before"]),
            record=entry["record"],
            exchange=entry.get("exchange"),
            url=entry.get("url", ""),
            detail=entry.get("detail", ""),
        )
    except (KeyError, TypeError, ValueError) as e:
        raise Unreadable(
            str(where), f"holds a line that is not an attempt ({e!r})"
        ) from e


def append(store: Store, attempt: Attempt) -> None:
    """Append an attempt to its source's log for the month it started in."""
    files.append_line(
        store.attempts(attempt.source, month(attempt.started)), attempt.line()
    )


def read(store: Store, source: str, newest_first: bool = False) -> Iterator[Attempt]:
    """Read a source's attempts a month at a time, each month's in the order written."""
    months = store.attempted(source)
    for at in reversed(months) if newest_first else months:
        path = store.attempts(source, at)
        for line in files.read_lines(path):
            yield parse(line, path)
