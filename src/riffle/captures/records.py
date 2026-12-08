"""WARC records, written and read with warcio: the one module that knows the format.

Each capture is one record in a gzip member of its own, so a file is read from any
record's offset without reading what comes before it. A fetch is a ``request`` record
and then a ``response`` record that holds the status line, the headers, and the body as
received, before content decoding. A fetch whose body is the feed's last capture again
is a ``revisit`` record, which holds the headers and points at that capture. A file a
person handed over, or a body kept without its exchange, is a ``resource`` record. Bytes
that are not as received and are the only copy left are a ``conversion`` record that
says what was done to what.

Every record names its source, feed, stamp, and capturer in fields of its own, and
carries the SHA-256 of its payload and of its block as ``sha256:<hex>``, the form
``sha256sum`` prints.

The payload lives inside its record. Whether a payload sits in the record or beside it
is decided here and nowhere else: ``append`` puts it there and ``load`` brings it back.
"""

import zlib
from collections.abc import Iterator
from dataclasses import dataclass
from datetime import datetime
from io import BytesIO
from pathlib import Path
from typing import IO, Any

from warcio.archiveiterator import ArchiveIterator
from warcio.exceptions import ArchiveLoadFailed
from warcio.statusandheaders import StatusAndHeaders
from warcio.utils import Digester
from warcio.warcwriter import WARCWriter

from riffle.common import times
from riffle.common.errors import Unreadable
from riffle.sources.contract import Headers, Request, Stamp

RESPONSE, REVISIT, RESOURCE, CONVERSION, REQUEST = (
    "response",
    "revisit",
    "resource",
    "conversion",
    "request",
)
CAPTURES = (RESPONSE, REVISIT, RESOURCE, CONVERSION)
"""The record types that are captures; a request record belongs to the one after it."""
SHA256 = "sha256:"
CHUNK = 1 << 20
FAILURES = (OSError, ArchiveLoadFailed, zlib.error, EOFError)
"""What reading a record file that is not sound raises."""


def why(error: BaseException) -> str:
    """Say briefly why a read failed, without repeating the bytes that failed it."""
    if isinstance(error, OSError):
        return str(error)
    if isinstance(error, zlib.error):
        return "it does not unpack"
    return "it ends early" if isinstance(error, EOFError) else "it is not a record"


class _Hex(Digester):  # type: ignore[misc]
    """A digest written as ``sha256sum`` writes it."""

    def __str__(self) -> str:
        return f"{self.type_}:{self.digester.hexdigest()}"


class _Writer(WARCWriter):  # type: ignore[misc]
    @staticmethod
    def _create_digester() -> Digester:
        return _Hex("sha256")


@dataclass(frozen=True)
class Draft:
    """One capture as it is about to be written."""

    kind: str
    source: str
    feed: str
    stamp: Stamp
    at: datetime
    """When it was captured: the record's own date."""
    url: str
    body: bytes
    capturer: str
    request: Request | None = None
    status_line: str | None = None
    headers: Headers = ()
    mime: str = "application/octet-stream"
    """The type of a resource or a conversion; an exchange's headers say its own."""
    conversion: str = ""
    """For a conversion, what was done to what."""
    note: str = ""
    """What a reader should know about the bytes, such as why a file was set aside."""
    refers_to: str = ""
    """The record this one points at: a revisit's original, or a conversion's source."""
    refers_to_url: str = ""
    refers_to_date: str = ""


@dataclass(frozen=True)
class Loaded:
    """One record read back."""

    kind: str
    fields: dict[str, str]
    """The record's own named fields."""
    status_line: str | None
    """The first line of the HTTP message the record holds; None when it holds none."""
    headers: Headers
    """That message's headers, in order."""
    body: bytes
    """The message body as sent, or the record's whole content if it has no message."""


def _path(url: str) -> str:
    """Return the request target of a URL: its path and query."""
    rest = url.split("://", 1)[-1]
    target = rest[rest.find("/") :] if "/" in rest else "/"
    return target.split("#", 1)[0]


def _fields(draft: Draft, sha256: str) -> dict[str, str]:
    fields = {
        "WARC-Date": times.stamp(draft.at),
        "WARC-Payload-Digest": SHA256 + sha256,
        "Riffle-Source": draft.source,
        "Riffle-Feed": draft.feed,
        "Riffle-Stamp": times.stamp(draft.stamp.at),
        "Riffle-Stamp-Basis": draft.stamp.basis,
        "Riffle-Capturer": draft.capturer,
    }
    if draft.conversion:
        fields["Riffle-Conversion"] = draft.conversion
    if draft.note:
        fields["Riffle-Note"] = draft.note
    if draft.refers_to:
        fields["WARC-Refers-To"] = draft.refers_to
    return fields


def append(out: IO[bytes], draft: Draft, sha256: str) -> str:
    """Append a capture's records to an open file, and return the capture's record id.

    Args:
        out: The file, open for appending in binary.
        draft: The capture.
        sha256: The SHA-256 of its body, as lowercase hex.
    """
    writer = _Writer(out, gzip=True, warc_version="1.1")
    fields = _fields(draft, sha256)
    answered = None
    if draft.status_line is not None:
        protocol, _space, status = draft.status_line.partition(" ")
        answered = StatusAndHeaders(status, list(draft.headers), protocol=protocol)
    if draft.kind == REVISIT:
        # warcio adds the payload digest of a revisit itself.
        del fields["WARC-Payload-Digest"]
        record = writer.create_revisit_record(
            draft.url,
            SHA256 + sha256,
            draft.refers_to_url,
            draft.refers_to_date,
            http_headers=answered,
            warc_headers_dict=fields,
        )
    else:
        record = writer.create_warc_record(
            draft.url,
            draft.kind,
            payload=BytesIO(draft.body),
            length=len(draft.body),
            warc_content_type="" if answered is not None else draft.mime,
            warc_headers_dict=fields,
            http_headers=answered,
        )
    if draft.request is not None:
        line = f"{draft.request.method} {_path(draft.request.url)} HTTP/1.1"
        sent = StatusAndHeaders(line, list(draft.request.headers), is_http_request=True)
        asked = {name: fields[name] for name in fields if name.startswith("Riffle-")}
        asked["WARC-Date"] = fields["WARC-Date"]
        asked["WARC-Concurrent-To"] = record.rec_headers.get_header("WARC-Record-ID")
        writer.write_record(
            writer.create_warc_record(
                draft.request.url, REQUEST, http_headers=sent, warc_headers_dict=asked
            )
        )
    writer.write_record(record)
    return str(record.rec_headers.get_header("WARC-Record-ID"))


class _Upto:
    """A file read from where it stands up to a byte it may not pass."""

    def __init__(self, f: IO[bytes], end: int | None) -> None:
        self.f, self.end = f, end

    def read(self, size: int = -1) -> bytes:
        if self.end is not None:
            left = max(0, self.end - self.f.tell())
            size = left if size < 0 else min(size, left)
        return self.f.read(size)

    def tell(self) -> int:
        return self.f.tell()


def load(path: Path, offset: int) -> Loaded:
    """Read the one record that starts at an offset of a file.

    Raises:
        Unreadable: No whole record starts there.
    """
    try:
        with path.open("rb") as f:
            f.seek(offset)
            record = next(iter(ArchiveIterator(f)), None)
            if record is None:
                raise Unreadable(path, f"holds no record at byte {offset:,}")
            answered = record.http_headers
            status_line = None
            headers: Headers = ()
            if answered is not None:
                status_line = f"{answered.protocol} {answered.statusline}"
                headers = tuple(answered.headers)
            return Loaded(
                kind=record.rec_type,
                fields=dict(record.rec_headers.headers),
                status_line=status_line,
                headers=headers,
                body=record.raw_stream.read(),
            )
    except FAILURES as e:
        raise Unreadable(path, f"cannot be read at byte {offset:,}: {why(e)}") from e


@dataclass(frozen=True)
class Seen:
    """One record met while reading a file: where it is and whether it is sound."""

    offset: int
    length: int
    kind: str
    record: str
    problems: tuple[str, ...]


def scan(path: Path, start: int = 0, end: int | None = None) -> Iterator[Seen]:
    """Read every record of a file from an offset, checking each against its digests.

    Raises:
        zlib.error: The bytes are not whole gzip members, which warcio would otherwise
            read as uncompressed records.
    """
    if members(path, start, end)[1] is not None:
        raise zlib.error("not whole gzip members")
    with path.open("rb") as f:
        f.seek(start)
        records = ArchiveIterator(_Upto(f, end), check_digests=True)
        for record in records:
            while record.content_stream().read(CHUNK):
                pass
            checked = record.digest_checker
            yield Seen(
                offset=records.get_record_offset(),
                length=records.get_record_length(),
                kind=record.rec_type,
                record=record.rec_headers.get_header("WARC-Record-ID"),
                problems=tuple(checked.problems) if checked.passed is False else (),
            )


def members(
    path: Path, start: int = 0, end: int | None = None
) -> tuple[list[tuple[int, int]], int | None]:
    """Find a file's whole gzip members between offsets, and where a broken one begins.

    Returns:
        Each whole member as (offset, length), and the offset of what follows the last
        of them when that is not the end (the file's, by default): a record cut off as
        it was written.
    """
    whole: list[tuple[int, int]] = []
    with path.open("rb") as f:
        f.seek(start)
        reading = _Upto(f, end)
        offset = start
        unpack: Any = None
        taken = 0
        rest = b""
        while True:
            data = rest or reading.read(CHUNK)
            rest = b""
            if not data:
                break
            if unpack is None:
                unpack, taken = zlib.decompressobj(zlib.MAX_WBITS | 16), 0
            try:
                unpack.decompress(data)
            except zlib.error:
                return whole, offset
            if unpack.eof:
                taken += len(data) - len(unpack.unused_data)
                whole.append((offset, taken))
                offset += taken
                rest, unpack = unpack.unused_data, None
            else:
                taken += len(data)
        return whole, (offset if unpack is not None else None)
