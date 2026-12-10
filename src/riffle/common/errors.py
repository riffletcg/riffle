"""Errors a person can act on: each says what went wrong and names the file or job."""

from pathlib import Path


class RiffleError(Exception):
    """A failure whose message is fit to show as it is."""


class Locked(RiffleError):
    """Another run holds the lock, so this one does nothing."""

    def __init__(self, path: Path, holder: str = "") -> None:
        """Say which lock is held, and by which process when the lock file names it."""
        by = f" by process {holder}" if holder else ""
        super().__init__(f"{path} is locked{by}: another run is doing this work")
        self.path = path


class Unreadable(RiffleError):
    """A file Riffle wrote or was given cannot be read as what it should be.

    Nothing is reset or overwritten: the file stays as it is for a person to look at.
    """

    def __init__(self, path: Path | str, why: str) -> None:
        """Say which file cannot be read, and why."""
        super().__init__(f"{path}: {why}")
        self.path = path
        self.why = why
