"""Files written whole or not at all, where Riffle keeps its data, and where its contracts are.

A write goes to a temporary name in the same directory, is synced to disk, and is renamed
over its target; then the directory is synced, so a crash leaves either the old file or the
new one. A line appended to a log is synced before the call returns. A file that exists
and cannot be read is an error, never an empty value.
"""

import json
import os
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from riffle.common.errors import Unreadable

DATA_ENV = "RIFFLE_DATA"


def _shipped(name: str, checkout: str) -> Path:
    """Return a folder the wheel carries: in the package when installed from one, else the checkout's."""
    package = Path(__file__).resolve().parents[1]
    shipped = package / name
    return shipped if shipped.is_dir() else package.parents[1] / checkout


CONTRACTS = _shipped("contracts", "contracts")
"""The table and release contracts, which the build writes and the release reader checks against."""
MESSAGES = _shipped("messages", "core/messages")
"""The core's words for each code a result can carry, one file a language."""


def data_dir(override: Path | None = None) -> Path:
    """Return the data directory: the override, else ``$RIFFLE_DATA``, else the XDG data home."""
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
        return self.root / "captures"

    @property
    def captures_private(self) -> Path:
        return self.root / "captures-private"

    @property
    def captures_owner(self) -> Path:
        return self.root / "captures-owner"

    def state(self, source: str) -> Path:
        """Return one source's collector state directory."""
        return self.root / "state" / source

    @property
    def digests(self) -> Path:
        return self.root / "digests"

    @property
    def parsed(self) -> Path:
        return self.root / "parsed"

    @property
    def builds(self) -> Path:
        return self.root / "builds"

    @property
    def pictures(self) -> Path:
        return self.root / "pictures"

    @property
    def runs(self) -> Path:
        return self.root / "runs"

    @property
    def analyses(self) -> Path:
        """Where an analysis writes its tables and charts when it is told nowhere else."""
        return self.root / "analyses"

    @property
    def releases(self) -> Path:
        return self.root / "releases"

    @property
    def jobs(self) -> Path:
        return self.root / "jobs"

    @property
    def cutover(self) -> Path:
        """Where the move from the earlier system keeps its evidence and what has moved."""
        return self.root / "cutover"

    @property
    def pipeline(self) -> Path:
        return self.root / "pipeline"

    @property
    def private_curation(self) -> Path:
        return self.root / "private-curation"


def layout(override: Path | None = None) -> Layout:
    """Return the layout of the data directory in use."""
    return Layout(data_dir(override))


def _sync_dir(folder: Path) -> None:
    fd = os.open(folder, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def atomic_write(path: Path, data: bytes | str) -> None:
    """Replace a file with data so that a reader sees the old file or the new one, never part.

    A write that fails leaves the target as it was and no temporary file behind.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(f".{path.name}.{os.getpid()}.part")
    body = data.encode("utf-8") if isinstance(data, str) else data
    try:
        with part.open("wb") as f:
            f.write(body)
            f.flush()
            os.fsync(f.fileno())
        part.replace(path)
    except BaseException:
        part.unlink(missing_ok=True)
        raise
    _sync_dir(path.parent)


def append_line(path: Path, line: str) -> None:
    """Append one line to a log and sync it, so the line outlives a crash after the call."""
    if "\n" in line:
        raise ValueError("a log line holds no line break")
    created = not path.exists()
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as f:
        f.write(line + "\n")
        f.flush()
        os.fsync(f.fileno())
    if created:
        _sync_dir(path.parent)


def write_json(path: Path, value: Any) -> None:
    """Write a JSON value atomically, keys sorted, so equal values give equal files."""
    atomic_write(path, json.dumps(value, indent=1, sort_keys=True, ensure_ascii=False) + "\n")


def read_json(path: Path, default: Any = None) -> Any:
    """Read a JSON file; the default when there is none.

    Raises:
        Unreadable: The file exists and is not JSON. It is left as it is.
    """
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return default
    except (OSError, UnicodeDecodeError) as e:
        raise Unreadable(path, f"cannot be read ({e})") from e
    try:
        return json.loads(text)
    except ValueError as e:
        raise Unreadable(path, f"is not JSON ({e}); it is left as it is, so mend or move it") from e
