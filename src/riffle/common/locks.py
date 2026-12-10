"""One advisory lock per job and per written directory, held for the whole operation.

A run that finds a lock held does not wait: the other run is doing its work. Only a lock
that guards a moment's work on a file every job shares is waited for. Locks are never
nested.
"""

import fcntl
import os
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

from riffle.common.errors import Locked


@contextmanager
def lock(path: Path, *, wait: bool = False) -> Iterator[None]:
    """Hold the lock at path until the block ends; the file names its holding process.

    Args:
        path: The lock file.
        wait: Whether to wait for the lock instead of refusing it when another process
            holds it.

    Raises:
        Locked: Another process holds it and wait was not given. The message names that
            process.
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a+", encoding="utf-8") as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX if wait else fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            f.seek(0)
            raise Locked(path, f.read().strip()) from None
        f.seek(0)
        f.truncate()
        f.write(f"{os.getpid()}\n")
        f.flush()
        yield
