"""Keep every list a source publishes in runs.

A run's first list is kept whole (its base), and each later list as a zstd difference
against that base, never against another difference. Any list is rebuilt from two files
at most, and a damaged difference loses only its own list.

    <folder>/<base's stamp>/<base's stamp>.json.zst       the base, whole
    <folder>/<base's stamp>/<base's stamp>.copy.json.zst  its second copy
    <folder>/<base's stamp>/<stamp>.diff.zst              a later list, against the base

A stamp is when the source made the list, in UTC: 2026-09-29T063603Z, or
2026-09-29T063603.215Z when the source gives fractions of a second.

How long a run lasts is the data's to say, not a setting. A new list goes into the
latest run as a difference while that difference is no bigger than the run's average
bytes per list so far (both copies of the base and every difference, over the run's
lists). The first list whose difference is bigger starts a new run, whole: each
difference carries every change since its base, so past that point a new base costs less
than going on. On GoatBots' 2025, a list a day, this kept 16.4% of what whole lists
take; the best fixed period (14 days) kept 16.5%. Mana Pool, at about 48 lists a day,
gets runs of under a day; Card Kingdom, at about 4, runs of days.

Two limits the data can't set. A run spans at most 30 days, so a base lost with its copy
takes at most a month of lists. And a zstd difference reaches back at most 2 GiB, its
largest window: a base and list bigger than that together start a new run.

The base is kept twice because it's the one file its whole run needs. Every file carries
zstd's checksum. Reading a base for a new difference reads both copies: a damaged one is
set aside (<name>.damaged-<UTC time>) and written again from the other. Every file is
read back, and its list checked against the list's SHA-256, before it counts as kept.
"""

import sys
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import BinaryIO

if sys.version_info >= (3, 14):
    from compression import zstd as zstd
else:
    from backports import zstd as zstd

from riffle import files
from riffle.common import hashing
from riffle.common.files import set_aside

# Half the bytes of level 9 on a 201 MB list, in about a minute (measured 2026-09-29).
LEVEL = 19
MOST_DAYS = timedelta(days=30)  # the lists a base lost with its copy can take
REACH = 1 << 31  # bytes a difference reaches back: zstd's largest window
SMALLEST = 8  # bytes zstd needs in a base to make a difference against it
BASE, COPY, DIFF = ".json.zst", ".copy.json.zst", ".diff.zst"
_P = zstd.CompressionParameter


class Unverified(OSError):
    """A written file that doesn't read back as its list; the disk is at fault.

    The file is set aside.
    """


class Damaged(OSError):
    """Neither copy of a run's base reads whole."""


class Taken(OSError):
    """A list is kept under this stamp already, and it isn't the one being kept."""


@dataclass(frozen=True)
class Kept:
    """A list kept, and how."""

    stamp: str
    """The list's name: when it was made, in UTC."""
    path: Path
    """Its file: the base's first copy, or its difference."""
    kind: str
    """"base" or "diff"."""
    size: int
    """The list's own bytes, as served."""
    stored: int
    """Bytes kept for it: both copies of a base."""
    sha256: str
    """Of the list as served."""
    file_sha256: str
    """Of the file kept; a base's two copies are the same bytes."""
    notes: tuple[str, ...] = field(default=())
    """Damage found and dealt with on the way."""


def name(at: datetime) -> str:
    """The stamp a list made at `at` is kept under."""
    at = at.astimezone(UTC)
    fraction = f".{at.microsecond:06d}".rstrip("0") if at.microsecond else ""
    return f"{at:%Y-%m-%dT%H%M%S}{fraction}Z"


def parse(stamp: str) -> datetime | None:
    """When a stamp says its list was made; None for a name that isn't one."""
    for fmt in ("%Y-%m-%dT%H%M%SZ", "%Y-%m-%dT%H%M%S.%fZ"):
        try:
            return datetime.strptime(stamp, fmt).replace(tzinfo=UTC)
        except ValueError:
            pass
    return None


def stamp_of(path: Path) -> str | None:
    """Return the stamp a kept list's file is named by.

    None for anything else in a run: a base's copy, a file being written, or one set
    aside.
    """
    if path.name.endswith(COPY):
        return None
    for suffix in (DIFF, BASE):
        if path.name.endswith(suffix):
            return path.name.removesuffix(suffix)
    return None


def runs(folder: Path) -> list[Path]:
    """The folder's runs, oldest first."""
    if not folder.is_dir():
        return []
    return sorted(p for p in folder.iterdir() if p.is_dir() and parse(p.name))


def kept(folder: Path) -> dict[str, Path]:
    """Every list kept in folder, by stamp, oldest first: the file it's rebuilt from."""
    found: dict[str, Path] = {}
    for run in runs(folder):
        for path in run.iterdir():
            stamp = stamp_of(path)
            if stamp is not None:
                found[stamp] = path
    return dict(sorted(found.items()))  # a folder lists its files in any order on Linux


def copies(run: Path) -> tuple[Path, Path]:
    """A run's base and its second copy."""
    return run / f"{run.name}{BASE}", run / f"{run.name}{COPY}"


# A kept file's SHA-256, under the name the collectors call it by.
file_sha256 = hashing.sha256


def _unpack(data: bytes, base: bytes | None = None) -> bytes:
    """A zstd frame's content; ZstdError if damaged, cut off, or on another base."""
    against = zstd.ZstdDict(base, is_raw=True).as_prefix if base is not None else None
    options: dict[int, int] = {zstd.DecompressionParameter.window_log_max: 31}
    reader = zstd.ZstdDecompressor(zstd_dict=against, options=options)
    out = reader.decompress(data)
    if not reader.eof:
        raise zstd.ZstdError("cut off")
    return out


def _pack(data: bytes, base: bytes | None = None) -> bytes:
    options: dict[int, int] = {_P.compression_level: LEVEL, _P.checksum_flag: 1}
    if base is None:
        return zstd.ZstdCompressor(options=options).compress(
            data, zstd.ZstdCompressor.FLUSH_FRAME
        )
    window = min(
        31, max(10, (len(base) + len(data)).bit_length())
    )  # zstd's range: 1 KiB to 2 GiB
    options |= {_P.window_log: window, _P.enable_long_distance_matching: 1}
    packer = zstd.ZstdCompressor(
        options=options, zstd_dict=zstd.ZstdDict(base, is_raw=True).as_prefix
    )
    return packer.compress(data, zstd.ZstdCompressor.FLUSH_FRAME)


@contextmanager
def writing(path: Path) -> Iterator[BinaryIO]:
    """Yield a file to write that becomes path, synced, only if the block finishes.

    The file is a hidden temporary file beside path, written whole or not at all, and on
    the disk before it is read back (riffle.common.files.replacing).
    """
    with files.replacing(path) as part, part.open("wb") as f:
        yield f


def write(path: Path, data: bytes) -> None:
    """Whole or not at all, and on the disk before it's read back."""
    with writing(path) as f:
        f.write(data)


def read_base(run: Path) -> bytes:
    """A run's base as served, from whichever copy reads whole; Damaged if neither."""
    for path in copies(run):
        try:
            return _unpack(path.read_bytes())
        except (OSError, zstd.ZstdError):
            continue
    raise Damaged(f"{run}: neither copy of its base reads whole")


def _base(run: Path) -> tuple[bytes, list[str]]:
    """Return a run's base for a new difference, and what was repaired.

    Both copies are read, and a damaged or missing one is set aside and written again
    from the other.
    """
    whole: tuple[bytes, bytes] | None = None  # (file, list)
    bad = []
    for path in copies(run):
        try:
            raw = path.read_bytes()
            listed = _unpack(raw)
        except (OSError, zstd.ZstdError):
            bad.append(path)
            continue
        whole = whole or (raw, listed)
    if whole is None:
        raise Damaged(f"{run.name}: neither copy of its base reads whole")
    notes = []
    for path in bad:
        said = f"{path.name} was missing"
        if path.exists():
            said = f"{path.name} was damaged: set aside as {set_aside(path).name}"
        write(path, whole[0])
        notes.append(f"{said}, and written again from the other copy")
    return whole[1], notes


def _verify(path: Path, sha256: str, base: bytes | None = None) -> None:
    """Read a file back as its list; a file that doesn't is set aside and Unverified."""
    try:
        back = _unpack(path.read_bytes(), base)
        ok = hashing.sha256(back) == sha256
    except (OSError, zstd.ZstdError):
        ok = False
    if not ok:
        aside = set_aside(path) if path.exists() else path
        raise Unverified(
            f"{path.name} didn't read back as the list written; set aside as "
            f"{aside.name}"
        )


def keep(folder: Path, at: datetime, data: bytes) -> Kept:
    """Keep a list made at `at`, as served.

    It is kept as a difference against the latest run's base while the run's rule
    allows, otherwise whole, starting a new run. It is read back and checked before it
    counts.

    Raises:
        Unverified: It does not read back as the list.
    """
    stamp, sha256 = name(at), hashing.sha256(data)
    earlier = kept(folder).get(stamp)
    if earlier is not None:
        return _again(earlier, sha256, len(data))
    notes: list[str] = []
    found = runs(folder)
    latest = found[-1] if found else None
    started = parse(latest.name) if latest else None
    if latest is not None and started is not None and abs(at - started) < MOST_DAYS:
        try:
            base, notes = _base(latest)
        except Damaged as e:
            notes = [
                f"{e}: its lists can't be rebuilt until one is restored; this list "
                "starts a new run"
            ]
            base = b""
        if len(base) >= SMALLEST and len(base) + len(data) <= REACH:
            diff = _pack(data, base)
            lists, stored = _run_so_far(latest)
            if len(diff) * lists <= stored:
                path = latest / f"{stamp}{DIFF}"
                write(path, diff)
                _verify(path, sha256, base)
                sums = (sha256, file_sha256(path))
                return Kept(
                    stamp, path, "diff", len(data), len(diff), *sums, tuple(notes)
                )
    whole = _pack(data)
    first, second = copies(folder / stamp)
    for path in (first, second):
        write(path, whole)
        _verify(path, sha256)
    return Kept(
        stamp,
        first,
        "base",
        len(data),
        2 * len(whole),
        sha256,
        file_sha256(first),
        tuple(notes),
    )


def matches(path: Path, sha256: str) -> bool:
    """Say whether a kept list's file rebuilds as the list with this SHA-256.

    False when it cannot be read.
    """
    try:
        return hashing.sha256(rebuild(path)) == sha256
    except (OSError, zstd.ZstdError):
        return False


def _again(path: Path, sha256: str, size: int) -> Kept:
    """Return a list kept already, as it was kept.

    A run cut off after keeping a list and before saying so keeps it again.

    Raises:
        Taken: The file under its stamp is another list, or cannot be read.
    """
    if not matches(path, sha256):
        raise Taken(
            f"{path.name}: another list is kept under the time this one was made"
        )
    stamp = stamp_of(path)
    # kept() named it.
    assert stamp is not None  # noqa: S101
    if path.name.endswith(DIFF):
        return Kept(
            stamp, path, "diff", size, path.stat().st_size, sha256, file_sha256(path)
        )
    return Kept(
        stamp, path, "base", size, 2 * path.stat().st_size, sha256, file_sha256(path)
    )


def _run_so_far(run: Path) -> tuple[int, int]:
    """A run's lists and their bytes: both copies of its base and every difference."""
    lists = stored = 0
    for path in run.iterdir():
        if path.name.endswith((DIFF, BASE)):  # BASE ends COPY too
            stored += path.stat().st_size
            lists += stamp_of(path) is not None
    return lists, stored


def rebuild(path: Path) -> bytes:
    """A kept list served from its file, a base or a difference with its run's base."""
    if path.name.endswith(DIFF):
        return _unpack(path.read_bytes(), read_base(path.parent))
    return _unpack(path.read_bytes())
