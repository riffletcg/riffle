"""Locks between runs: a scheduled job and a run by hand never overlap, and two jobs never
write one file at once."""

import fcntl
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def held(path: Path, wait: bool = False) -> Iterator[bool]:
    """Whether this run holds path's lock, until the block ends. Never waits: a run that finds
    it held has another run doing its work. With wait it takes its turn instead, for a lock
    that guards a moment's work on a file every job shares, and always holds it."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w") as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX if wait else fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            yield False
            return
        yield True
