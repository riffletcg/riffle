"""Where a release is published: a bucket, reached through one small seam.

A channel holds objects by path and never changes one: putting different bytes where an
object is already refused, so a published file stays as it was, and putting the same
bytes again does nothing, so a step that failed half-way is simply run again. The index
and its signature are the only objects replaced, and a bucket's lock rules leave them
out. An object is removed only once its bucket's lock on it has ended.

``Rclone`` is a real bucket, through the rclone command and a remote the owner has set
up with his own credentials (an R2 bucket, or a plain folder). ``Folder`` is the
stand-in for tests and rehearsals: a folder that keeps the lock rules a bucket keeps, by
prefix and number of days, so a test sees what the bucket would refuse.
"""

import json
import subprocess
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path, PurePosixPath
from typing import Protocol

from riffle.common import files, times
from riffle.common.errors import RiffleError
from riffle.releases.signing import BUNDLE

INDEX = "index.json"
REPLACED = frozenset({INDEX, INDEX + BUNDLE})
"""The index and its signature: the only objects a bucket replaces."""
LATEST = "latest"
# rclone's exit codes for a folder and for a file that is not there.
_NOT_FOUND = (3, 4)


class Refused(RiffleError):
    """A channel refused to change an object."""


class Channel(Protocol):
    """A bucket of objects by path."""

    def get(self, path: str) -> bytes | None:
        """Return an object's bytes; none when there is no such object."""
        ...

    def put(self, path: str, data: bytes) -> None:
        """Put an object, unless the same bytes are there already.

        Raises:
            Refused: Other bytes are there, and the object is not the index.
        """
        ...

    def delete(self, path: str) -> None:
        """Remove an object.

        Raises:
            Refused: The bucket's lock still holds it.
        """
        ...

    def list(self, prefix: str) -> list[str]:
        """Return the paths of the objects under a prefix."""
        ...


def _safe(path: str) -> str:
    held = PurePosixPath(path)
    if held.is_absolute() or ".." in held.parts or not held.parts:
        raise RiffleError(f"{path} is not a path inside a bucket")
    return str(held)


def locks(
    datasets: Iterable[str] = (), latest: int = 7, deposit: int = 365
) -> dict[str, int]:
    """Return a public bucket's lock rules: days by prefix.

    There is a rule for ``latest/`` and for each dataset's deposits.
    """
    return {f"{LATEST}/": latest} | {f"{name}/": deposit for name in datasets}


@dataclass
class Folder:
    """A folder standing in for a bucket, keeping its lock rules.

    Args:
        root: The folder.
        rules: Days an object is held, by the prefix it is under; an object under none
            is not held.
        clock: The time the lock is judged at.
    """

    root: Path
    rules: Mapping[str, int] = field(default_factory=dict)
    clock: Callable[[], datetime] = times.now

    @property
    def _held(self) -> Path:
        return self.root / ".locks.json"

    def _locks(self) -> dict[str, str]:
        held: dict[str, str] = files.read_json(self._held, {})
        return held

    def get(self, path: str) -> bytes | None:
        """Return an object's bytes; none when there is no such object."""
        target = self.root / _safe(path)
        return target.read_bytes() if target.is_file() else None

    def put(self, path: str, data: bytes) -> None:
        """Put an object and lock it as its prefix's rule says.

        Do nothing when the same bytes are there already.

        Raises:
            Refused: Other bytes are there, and the object is not the index.
        """
        target = self.root / _safe(path)
        if target.is_file():
            if target.read_bytes() == data:
                return
            if path not in REPLACED:
                raise Refused(
                    f"{path} is already published with other bytes, and is never "
                    "changed"
                )
        files.atomic_write(target, data)
        days = next(
            (days for prefix, days in self.rules.items() if path.startswith(prefix)), 0
        )
        if days and path not in REPLACED:
            held = self._locks() | {
                path: (self.clock() + timedelta(days=days)).isoformat()
            }
            files.write_json(self._held, held)

    def delete(self, path: str) -> None:
        """Remove an object, and any folder it leaves empty.

        Raises:
            Refused: Its lock has not ended.
        """
        held = self._locks()
        until = held.get(path)
        if until is not None and self.clock() < datetime.fromisoformat(until):
            raise Refused(f"{path} is locked until {until}")
        target = self.root / _safe(path)
        target.unlink(missing_ok=True)
        for folder in target.parents:
            if folder == self.root or any(folder.iterdir()):
                break
            folder.rmdir()
        if until is not None:
            del held[path]
            files.write_json(self._held, held)

    def list(self, prefix: str) -> list[str]:
        """Return the paths of the objects under a prefix."""
        base = self.root / prefix
        found = base.rglob("*") if base.is_dir() else ()
        return sorted(
            str(path.relative_to(self.root))
            for path in found
            if path.is_file() and not path.name.startswith(".")
        )


@dataclass(frozen=True)
class Rclone:
    """A bucket via rclone, such as ``r2:riffle-data``; rclone holds the credentials.

    The bucket's own lock rules hold its objects; this class only refuses to replace
    one.
    """

    remote: str
    command: str = "rclone"

    def _where(self, path: str) -> str:
        return f"{self.remote.rstrip('/')}/{_safe(path)}"

    def _run(
        self, *words: str, given: bytes | None = None, missing: bytes | None = None
    ) -> bytes:
        try:
            done = subprocess.run(
                [self.command, *words],
                input=given,
                capture_output=True,
                check=True,
                timeout=3600,
            )
        except FileNotFoundError as e:
            raise RiffleError(
                f"{self.command} is not installed, so {self.remote} cannot be reached"
            ) from e
        except subprocess.CalledProcessError as e:
            if missing is not None and e.returncode in _NOT_FOUND:
                return missing
            raise Refused(
                f"{self.command} {words[0]} failed: "
                f"{e.stderr.decode(errors='replace').strip()}"
            ) from e
        return done.stdout

    def get(self, path: str) -> bytes | None:
        """Return an object's bytes; none when there is no such object."""
        held = self._run("lsjson", self._where(path), missing=b"[]")
        if not json.loads(held):
            return None
        return self._run("cat", self._where(path))

    def put(self, path: str, data: bytes) -> None:
        """Put an object, unless the same bytes are there already.

        Raises:
            Refused: Other bytes are there, and the object is not the index.
        """
        held = self.get(path)
        if held == data:
            return
        if held is not None and path not in REPLACED:
            raise Refused(
                f"{path} is already published with other bytes, and is never changed"
            )
        self._run("rcat", self._where(path), given=data)

    def delete(self, path: str) -> None:
        """Remove an object; the bucket's own lock refuses one it still holds."""
        self._run("deletefile", self._where(path))

    def list(self, prefix: str) -> list[str]:
        """Return the paths of the objects under a prefix."""
        where = self._where(prefix) if prefix else self.remote
        found = self._run("lsf", "--recursive", "--files-only", where, missing=b"")
        base = prefix.rstrip("/")
        return sorted(
            f"{base}/{line}" if base else line
            for line in found.decode().splitlines()
            if line
        )
