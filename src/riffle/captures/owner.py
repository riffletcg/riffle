"""Keeping a file a person hands over: a collection's export, say, or a rules document.

The file is kept whole as a resource record, dated by when it was last changed. The same
bytes handed over twice are kept once. A file of the owner's own goes to the owner's
store, which no public build reads. A file a person downloaded by hand from a source's
own address goes, with that address, to the store the source's definition names, as if
collected: so a publisher whose terms forbid scripts on its site, such as Wizards with
its rules documents, is read without a collector ever running.
"""

import mimetypes
from datetime import UTC, datetime
from pathlib import Path
from urllib.parse import urlsplit

from riffle.captures import places
from riffle.captures.writing import OWNER, Writer, Written
from riffle.common import files, hashing, times
from riffle.common.errors import RiffleError
from riffle.sources.contract import Stamp
from riffle.sources.definition import Definition

FEED = "collection"


class Elsewhere(RiffleError):
    """A file handed over as a source's names an address that is not the source's."""


def add(
    path: Path, source: str, feed: str = FEED, *, root: Path | None = None
) -> Written:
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
    return _kept(path, source, feed, places.OWNER, f"urn:riffle:{source}:{feed}", root)


def published(
    path: Path,
    defined: Definition,
    feed: str,
    url: str,
    *,
    root: Path | None = None,
) -> Written:
    """Keep a file a person downloaded from a source's address.

    It goes in the store the source's definition names.

    Args:
        path: The file.
        defined: The source's definition.
        feed: What the file is, among the things that source gives.
        url: Where the file was downloaded from, which a build names as its address.
        root: The data directory; the one in use when not given.

    Returns:
        The capture, and whether this call wrote it or the same bytes were kept already.

    Raises:
        Elsewhere: The address is not https at one of the source's hosts.
        Locked: Another run is writing this source.
        OSError: The file cannot be read.
    """
    parts = urlsplit(url)
    if parts.scheme != "https" or parts.hostname not in defined.hosts:
        raise Elsewhere(
            f"{url} is not an https address at one of {defined.name}'s hosts: "
            + ", ".join(defined.hosts)
        )
    return _kept(path, defined.name, feed, defined.store, url, root)


def _kept(
    path: Path, source: str, feed: str, store: str, url: str, root: Path | None
) -> Written:
    """Keep a file in a store under a source's feed, with its address.

    Nothing is kept when its bytes already are.
    """
    body = path.read_bytes()
    changed = datetime.fromtimestamp(path.stat().st_mtime, UTC)
    with Writer(files.layout(root), source, store, OWNER) as writer:
        sha256 = hashing.sha256(body)
        kept = next(
            (
                capture
                for capture in writer.index.captures([feed])
                if capture.sha256 == sha256
            ),
            None,
        )
        if kept is not None:
            return Written(kept, False)
        return writer.resource(
            feed,
            url,
            body,
            Stamp(changed, "the file's modified time"),
            times.now(),
            mimetypes.guess_type(path.name)[0] or "application/octet-stream",
            f"handed over as {path.name}",
        )
