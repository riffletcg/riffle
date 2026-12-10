"""Looking inside a body just enough to say if it is whole, empty, and when it was made.

A provider recognises what it can tell cheaply and surely: a compressed stream that ends
before it should, a JSON document that does not close, an archive without the file it
exists to carry, a list with no rows, and the time a source wrote into its own file.
Whether the content is right is not judged here. Every unpacking is bounded, and an
archive's entries are checked by name and size before one is read.
"""

import io
import json
import lzma
import re
import zipfile
import zlib
from collections.abc import Iterator
from typing import Any

HEAD = 4096
SMALL = 4096
CHUNK = 1 << 20
_ZIP_DAMAGE = (
    zipfile.BadZipFile,
    zlib.error,
    lzma.LZMAError,
    EOFError,
    NotImplementedError,
    RuntimeError,
    ValueError,
)


GZIP = zlib.MAX_WBITS | 16
"""Window bits that read a gzip stream; ``zlib.MAX_WBITS`` alone reads a zlib one."""


class PastLimit(ValueError):
    """A compressed stream unpacks past the most bytes it may."""


class Inflater:
    """Unpack a compressed stream arriving in pieces, member by member, within a limit.

    A gzip file may be several members one after another, and each is unpacked. Each
    step gives CHUNK bytes at most and never more than one byte past the limit, so no
    piece of the stream unpacks whole in memory.
    """

    def __init__(self, most: int, wbits: int = GZIP) -> None:
        """Start a stream that may unpack to most bytes, read with the given wbits."""
        self.most, self.out, self.wbits = most, 0, wbits
        self.unpacker = zlib.decompressobj(wbits)
        self.within = False

    @property
    def whole(self) -> bool:
        """Return whether what came so far ends where a member does."""
        return not self.within

    def pieces(self, data: bytes) -> Iterator[bytes]:
        """Yield what the stream's next bytes unpack to, a step at a time.

        Raises:
            PastLimit: The stream unpacks past the most bytes it may.
            zlib.error: The stream is damaged, or something that is not a member follows
                one.
        """
        more = bool(data)
        while more:
            self.within = True
            step = min(CHUNK, self.most + 1 - self.out)
            out = self.unpacker.decompress(data, step)
            self.out += len(out)
            # A step stops one byte past the limit, and what came within it is handed on
            # first.
            past = self.out > self.most
            taken = out[:-1] if past else out
            if taken:
                yield taken
            if past:
                raise PastLimit(f"unpacks past the limit of {self.most:,} bytes")
            if self.unpacker.eof:
                data, self.within = self.unpacker.unused_data, False
                self.unpacker = zlib.decompressobj(self.wbits)
                more = bool(data)
            else:
                data = self.unpacker.unconsumed_tail
                # A full step out can leave more held back, which the next step brings
                # out.
                more = bool(data) or len(out) == step


def inflated(data: bytes, most: int, wbits: int = GZIP) -> Iterator[bytes]:
    """Yield what a whole compressed stream unpacks to, as ``Inflater`` does.

    Raises:
        PastLimit: The stream unpacks past most bytes.
        zlib.error: The data is damaged, or something that is not a member follows the
            last.
        EOFError: The data ends inside a member.
    """
    inflater = Inflater(most, wbits)
    view = memoryview(data)
    for start in range(0, len(view), CHUNK):
        yield from inflater.pieces(bytes(view[start : start + CHUNK]))
    if not inflater.whole:
        raise EOFError("the data ends inside a member")


def gzip_problem(data: bytes, most: int) -> str:
    """Say what is wrong with a gzip file without keeping its content; "" if nothing."""
    if data[:2] != b"\x1f\x8b":
        return "it is not gzip"
    try:
        for _v in inflated(data, most):
            pass
    except PastLimit as e:
        return f"it {e}"
    except zlib.error as e:
        return f"it is corrupt ({e})"
    except EOFError:
        return "it is cut off before its end"
    return ""


def xz_problem(data: bytes, most: int) -> str:
    """Say what is wrong with an xz file without keeping its content; "" if nothing."""
    unpacker = lzma.LZMADecompressor(format=lzma.FORMAT_XZ)
    try:
        out = 0
        view = memoryview(data)
        for start in range(0, len(view), CHUNK):
            piece = bytes(view[start : start + CHUNK])
            while piece or (unpacker.needs_input is False and not unpacker.eof):
                out += len(unpacker.decompress(piece, CHUNK))
                piece = b""
                if out > most:
                    return f"it unpacks past the limit of {most:,} bytes"
            if unpacker.eof:
                break
    except lzma.LZMAError:
        return "it is not xz"
    return "" if unpacker.eof else "it is cut off before its end"


def unwrapped(data: bytes, wrapper: tuple[bytes, bytes] | None) -> bytes:
    """Return a document without the markup a server sometimes wraps it in."""
    text = data.strip()
    if wrapper and text.startswith(wrapper[0]) and text.endswith(wrapper[1]):
        return text[len(wrapper[0]) : len(text) - len(wrapper[1])].strip()
    return text


def json_problem(data: bytes) -> str:
    """Say why a body is not a whole JSON document, judged by its two ends; "" if whole.

    A document of tens of megabytes is not parsed to learn that it was cut off: it must
    open as an object or an array and close as the same.
    """
    text = data.strip()
    pairs = {b"{": b"}", b"[": b"]"}
    closes = pairs.get(text[:1])
    if closes is None:
        return "it does not open as JSON"
    return "" if text.endswith(closes) else "it does not close as JSON: it is cut off"


def rows(data: bytes, key: str) -> tuple[str, str]:
    """Say what a JSON object's rows, under a key, lack.

    That is what is missing, and what is empty.

    Only a small document is parsed: one that holds rows is far larger than one that
    holds none, and a large one is not read through to learn that it has some.

    Returns:
        Two texts, both empty when nothing is known to be wrong. The first says the
        document is not an object with that key; the second that the key holds nothing.
    """
    if len(data) > SMALL:
        return "", ""
    try:
        doc = json.loads(data)
    except ValueError:
        return "it is not JSON", ""
    if not isinstance(doc, dict) or key not in doc:
        return f"it has no {key}", ""
    return "", "" if doc[key] else f"its {key} holds nothing"


def first_object(data: bytes, key: str) -> dict[str, Any]:
    """Return a document's opening object under a key, such as its ``meta``; {} if none.

    Only an object that is the document's first member, holds no nested value, and ends
    within the first few kilobytes is read: anything else is not what a source's stamp
    lives in.
    """
    found = re.match(
        rb'\s*\{\s*"%s"\s*:\s*(\{[^{}]*\})' % re.escape(key.encode()), data[:HEAD]
    )
    if found is None:
        return {}
    try:
        value = json.loads(found.group(1))
    except ValueError:
        return {}
    return value if isinstance(value, dict) else {}


def leading_fields(data: bytes) -> dict[str, Any]:
    """Return a document's top-level members that come before its first nested value."""
    text = data[:HEAD].decode("utf-8", errors="replace").lstrip()
    if not text.startswith("{"):
        return {}
    nested = [at for at in (text.find("[", 1), text.find("{", 1)) if at > 0]
    end = text.rfind(",", 0, min(nested, default=len(text)))
    if end < 0:
        return {}
    try:
        value = json.loads(text[:end] + "}")
    except ValueError:
        return {}
    return value if isinstance(value, dict) else {}


def open_zip(data: bytes) -> zipfile.ZipFile | None:
    """Open a zip held in memory; None when it is not one."""
    try:
        return zipfile.ZipFile(io.BytesIO(data))
    except _ZIP_DAMAGE:
        return None


def zip_entry(archive: zipfile.ZipFile, entry: str, most: int) -> bytes | str:
    """Read one file of a zip, or say why it cannot be read as what it claims."""
    try:
        size = archive.getinfo(entry).file_size
        if size > most:
            return f"{entry} unpacks to {size:,} bytes, past the limit of {most:,}"
        with archive.open(entry) as f:
            body = f.read(most + 1)
    except _ZIP_DAMAGE:
        return f"{entry} is damaged"
    return (
        body
        if len(body) <= most
        else f"{entry} unpacks past the limit of {most:,} bytes"
    )


def zip_damage(archive: zipfile.ZipFile, most: int) -> str:
    """Say which zip member is damaged or too big for what it claims; "" if none is."""
    for info in archive.infolist():
        if info.file_size > most:
            return (
                f"{info.filename} unpacks to {info.file_size:,} bytes, past the "
                f"limit of {most:,}"
            )
    try:
        broken = archive.testzip()
    except _ZIP_DAMAGE as e:
        return f"it is damaged ({type(e).__name__})"
    return f"{broken} is damaged" if broken else ""


def held(archive: zipfile.ZipFile) -> str:
    """Name a zip's first few files, for a message."""
    names = archive.namelist()
    more = f", and {len(names) - 3:,} more" if len(names) > 3 else ""
    return ", ".join(names[:3]) + more or "nothing"
