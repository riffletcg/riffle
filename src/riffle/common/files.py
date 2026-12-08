"""Files written whole or not at all, and where Riffle keeps its data and its contracts.

A write goes to a temporary name in the same directory, is synced to disk, and is
renamed over its target; then the directory is synced, so a crash leaves either the old
file or the new one. A line appended to a log is synced before the call returns. A file
that exists and cannot be read is an error, never an empty value.
"""

import json
import os
import tomllib
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from riffle.common import times
from riffle.common.errors import Unreadable

DATA_ENV = "RIFFLE_DATA"


def _shipped(name: str, checkout: str) -> Path:
    """Return a folder the wheel carries.

    It is in the package when installed from a wheel, else in the checkout.
    """
    package = Path(__file__).resolve().parents[1]
    shipped = package / name
    return shipped if shipped.is_dir() else package.parents[1] / checkout


CONTRACTS = _shipped("contracts", "contracts")
"""The table and release contracts.

The build writes them and the release reader checks against them."""


def data_dir(override: Path | None = None) -> Path:
    """Return the data directory.

    It is the override, else ``$RIFFLE_DATA``, else the XDG data home.
    """
    if override is not None:
        return override
    named = os.environ.get(DATA_ENV)
    if named:
        return Path(named).expanduser()
    home = os.environ.get("XDG_DATA_HOME")
    return (Path(home) if home else Path.home() / ".local" / "share") / "riffle"


@dataclass(frozen=True)
class Layout:
    """The directories under the data directory, each with one writer."""

    root: Path

    @property
    def captures(self) -> Path:
        """The public capture store."""
        return self.root / "captures"

    @property
    def captures_private(self) -> Path:
        """The capture store of what may not be published."""
        return self.root / "captures-private"

    @property
    def captures_owner(self) -> Path:
        """The capture store of the owner's own files."""
        return self.root / "captures-owner"

    def state(self, source: str) -> Path:
        """Return one source's collector state directory."""
        return self.root / "state" / source

    @property
    def digests(self) -> Path:
        """The daily digests of each store's captures."""
        return self.root / "digests"

    @property
    def parsed(self) -> Path:
        """Each capture parsed once, into rows a staging model reads."""
        return self.root / "parsed"

    @property
    def builds(self) -> Path:
        """The builds kept, and which build each dataset is read from."""
        return self.root / "builds"

    @property
    def pictures(self) -> Path:
        """The cache of card pictures."""
        return self.root / "pictures"

    @property
    def runs(self) -> Path:
        """The record of each analysis run."""
        return self.root / "runs"

    @property
    def analyses(self) -> Path:
        """Where an analysis writes its tables and charts when told nowhere else."""
        return self.root / "analyses"

    @property
    def releases(self) -> Path:
        """The releases staged and published."""
        return self.root / "releases"

    @property
    def jobs(self) -> Path:
        """The timer jobs' log, marks, and state."""
        return self.root / "jobs"

    @property
    def cutover(self) -> Path:
        """Where the move from the earlier system keeps its evidence and what moved."""
        return self.root / "cutover"

    @property
    def private_curation(self) -> Path:
        """What a person curates that is never published."""
        return self.root / "private-curation"


def layout(override: Path | None = None) -> Layout:
    """Return the layout of the data directory in use."""
    return Layout(data_dir(override))


def sync(path: Path) -> None:
    """Sync a file or folder to disk; a folder is synced so a rename in it lasts."""
    fd = os.open(path, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


@contextmanager
def replacing(path: Path) -> Iterator[Path]:
    """Yield a temporary file beside path; it takes path's place when the block ends.

    The temporary file is synced, renamed over path, and then its folder is synced, so a
    crash leaves either the old file or the new one. A block that raises, or a sync or
    rename that fails, leaves path as it was and no temporary file behind. It is the
    form of ``atomic_write`` for a file that something else writes, such as a database's
    export.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(f".{path.name}.{os.getpid()}.part")
    try:
        yield part
        sync(part)
        part.replace(path)
    except BaseException:
        part.unlink(missing_ok=True)
        raise
    sync(path.parent)


def atomic_write(path: Path, data: bytes | str) -> None:
    """Replace a file with data so a reader sees the old file or the new, never part.

    A write that fails leaves the target as it was and no temporary file behind.
    """
    with replacing(path) as part:
        part.write_bytes(data.encode("utf-8") if isinstance(data, str) else data)


def append_line(path: Path, line: str) -> None:
    """Append a line to a log and sync it, so it outlives a crash after the call."""
    if "\n" in line:
        raise ValueError("a log line holds no line break")
    created = not path.exists()
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as f:
        f.write(line + "\n")
        f.flush()
        os.fsync(f.fileno())
    if created:
        sync(path.parent)


def set_aside(path: Path) -> Path:
    """Move a damaged file beside itself under a dated name.

    Nothing written in its place then loses it.

    Returns:
        Where it was moved: <name>.damaged-<UTC time>, with -1, -2, and so on after a
        name taken.
    """
    named = f"{path.name}.damaged-{times.compact(times.now())}"
    aside, n = path.with_name(named), 0
    while aside.exists():
        n += 1
        aside = path.with_name(f"{named}-{n}")
    path.replace(aside)
    sync(path.parent)
    return aside


def write_json(path: Path, value: Any) -> None:
    """Write a JSON value atomically, keys sorted, so equal values give equal files."""
    atomic_write(
        path, json.dumps(value, indent=1, sort_keys=True, ensure_ascii=False) + "\n"
    )


def write_versioned(path: Path, version: int, data: object) -> None:
    """Write a state file whole, as ``{"version": version, "data": data}``."""
    write_json(path, {"version": version, "data": data})


def read_versioned(path: Path, version: int) -> dict[str, Any] | None:
    """Read a state file ``write_versioned`` wrote; None when there is no file.

    A file saved before state files carried a version holds the data itself, and is read
    as the version given.

    Raises:
        Unreadable: The file is not JSON, does not hold a table, or is of another
            version. It is left as it is.
    """
    text = read_text(path)
    if text is None:
        return None
    held: object = _parsed(path, text)
    if isinstance(held, dict):
        data = (
            held.get("data")
            if held.keys() == {"version", "data"} and held["version"] == version
            else None
        )
        if "version" not in held:
            return held
        if isinstance(data, dict):
            return data
    raise Unreadable(path, f"is not version {version}'s state")


def read_text(path: Path) -> str | None:
    """Read a text file in UTF-8; None when there is none.

    Raises:
        Unreadable: The file exists and cannot be read as UTF-8 text.
    """
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return None
    except (OSError, UnicodeDecodeError) as e:
        raise Unreadable(path, f"cannot be read ({e})") from e


def read_lines(path: Path) -> list[str]:
    """Read a text file's lines, such as a log's; none when there is no file.

    Raises:
        Unreadable: The file exists and cannot be read as UTF-8 text.
    """
    return (read_text(path) or "").splitlines()


def read_json(path: Path, default: Any = None) -> Any:
    """Read a JSON file; the default when there is none.

    Raises:
        Unreadable: The file exists and is not JSON. It is left as it is.
    """
    text = read_text(path)
    return default if text is None else _parsed(path, text)


def _parsed(path: Path, text: str) -> Any:
    try:
        return json.loads(text)
    except ValueError as e:
        raise Unreadable(
            path, f"is not JSON ({e}); it is left as it is, so mend or move it"
        ) from e


def read_toml(path: Path) -> dict[str, Any] | None:
    """Read a TOML file's table; None when there is no file.

    Raises:
        Unreadable: The file exists and is not TOML. It is left as it is.
    """
    text = read_text(path)
    if text is None:
        return None
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        raise Unreadable(path, f"is not TOML ({e})") from e
