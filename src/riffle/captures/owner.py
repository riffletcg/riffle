"""Keeping a file a person hands over: an export of a collection, say.

The file is kept whole in the owner's store as a resource record, dated by when it was
last changed. The same bytes handed over twice are kept once.
"""

import mimetypes
from datetime import UTC, datetime
from pathlib import Path

from riffle.captures import places
from riffle.captures.writing import OWNER, Writer, Written
from riffle.common import files, hashing, times
from riffle.sources.contract import Stamp

FEED = "collection"


def add(path: Path, source: str, feed: str = FEED, *, root: Path | None = None) -> Written:
    """Keep a file in the owner's store, under the source it came from.

    Args:
        path: The file.
        source: What made the file, such as the application that exported it.
        feed: What the file is, among the things that source gives.
        root: The data directory; the one in use when not given.

    Returns:
        The capture, and whether this call wrote it or the same bytes were kept already.

    Raises:
        Locked: Another run is writing this source.
        OSError: The file cannot be read.
    """
    body = path.read_bytes()
    changed = datetime.fromtimestamp(path.stat().st_mtime, UTC)
    with Writer(files.layout(root), source, places.OWNER, OWNER) as writer:
        sha256 = hashing.sha256(body)
        kept = next((capture for capture in writer.index.captures([feed]) if capture.sha256 == sha256), None)
        if kept is not None:
            return Written(kept, False)
        return writer.resource(
            feed,
            f"urn:riffle:{source}:{feed}",
            body,
            Stamp(changed, "the file's modified time"),
            times.now(),
            mimetypes.guess_type(path.name)[0] or "application/octet-stream",
            f"handed over as {path.name}",
        )
