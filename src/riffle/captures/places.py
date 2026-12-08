"""Where the capture store keeps things on disk.

There are three stores of one layout: ``captures`` for sources whose files may be passed
on, ``captures-private`` for sources whose terms forbid that, and ``captures-owner`` for
the files a person hands over. Inside a store everything is filed by source and by the
month of the capture, in UTC:

    layout_version                       the layout's version, "2"
    warc/<source>/<yyyy>/<mm>/<source>-<yyyymmddThhmmssZ>-<n>.warc.gz
                                         the records, appended until the file is full
    index/<source>/<yyyy>/<mm>.journal   one index line a capture, in the order written
    index/<source>/<yyyy>/<mm>.cdxj      the same lines sorted, once the month is over
    attempts/<source>/<yyyy>/<mm>.jsonl  one line an attempt, whatever it came to
    exchanges/<source>/<yyyy>/<mm>/<source>-<yyyymmddThhmmssZ>-<n>.warc.gz
                                         every answer no capture was made of (an error,
                                         a throttle, a 304, an answer cut short), with
                                         the request that asked for it

Nothing in this module reads or writes a file's contents; it only says where each is.
"""

from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

from riffle.common.files import Layout

PUBLIC = "captures"
PRIVATE = "captures-private"
OWNER = "captures-owner"
STORES = (PUBLIC, PRIVATE, OWNER)
LAYOUT_VERSION = "2"

Month = tuple[int, int]


def month(at: datetime) -> Month:
    """Return the UTC year and month a time falls in."""
    at = at.astimezone(UTC)
    return at.year, at.month


def _months(folder: Path, suffix: str) -> list[Month]:
    found = folder.glob(f"[0-9][0-9][0-9][0-9]/[0-9][0-9]{suffix}")
    return sorted((int(path.parent.name), int(path.name[:2])) for path in found)


@dataclass(frozen=True)
class Store:
    """One of the three stores, by its folder."""

    root: Path

    @property
    def name(self) -> str:
        """Return the store's name: its folder's."""
        return self.root.name

    @property
    def version(self) -> Path:
        """Return the file that names the store's layout."""
        return self.root / "layout_version"

    @property
    def warc(self) -> Path:
        """Return the folder of every source's record files."""
        return self.root / "warc"

    def warcs(self, source: str, at: Month) -> Path:
        """Return the folder of a source's record files for one month."""
        return self.warc / source / f"{at[0]:04d}" / f"{at[1]:02d}"

    def journal(self, source: str, at: Month) -> Path:
        """Return a source's index lines of one month, in the order written."""
        return self.root / "index" / source / f"{at[0]:04d}" / f"{at[1]:02d}.journal"

    def sorted(self, source: str, at: Month) -> Path:
        """Return a source's sorted index lines of one month, once the month is over."""
        return self.journal(source, at).with_suffix(".cdxj")

    def attempts(self, source: str, at: Month) -> Path:
        """Return a source's attempt log of one month."""
        return self.root / "attempts" / source / f"{at[0]:04d}" / f"{at[1]:02d}.jsonl"

    def exchanges(self, source: str, at: Month) -> Path:
        """Return the folder of a source's exchange log files for one month."""
        return self.root / "exchanges" / source / f"{at[0]:04d}" / f"{at[1]:02d}"

    def recorded(self, source: str) -> list[Month]:
        """List the months a source has record files for, oldest first."""
        return _months(self.warc / source, "")

    def indexed(self, source: str) -> list[Month]:
        """List the months a source has index lines for, oldest first."""
        return _months(self.root / "index" / source, ".journal")

    def attempted(self, source: str) -> list[Month]:
        """List the months a source has attempt lines for, oldest first."""
        return _months(self.root / "attempts" / source, ".jsonl")

    def exchanged(self, source: str) -> list[Month]:
        """List the months a source has exchange log files for, oldest first."""
        return _months(self.root / "exchanges" / source, "")

    def sources(self) -> list[str]:
        """List every source the store holds anything for."""
        names: set[str] = set()
        for part in ("warc", "index", "attempts", "exchanges"):
            folder = self.root / part
            if folder.is_dir():
                names |= {path.name for path in folder.iterdir() if path.is_dir()}
        return sorted(names)


def store(layout: Layout, name: str) -> Store:
    """Return one of the three stores of a data directory, by its name."""
    if name not in STORES:
        raise ValueError(
            f"{name!r} is not a capture store: they are {', '.join(STORES)}"
        )
    return Store(layout.root / name)


def stores(layout: Layout) -> list[Store]:
    """Return the three stores of a data directory."""
    return [store(layout, name) for name in STORES]
