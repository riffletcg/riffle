"""Hold locks between runs.

A scheduled job and a run by hand never overlap, and two jobs never write one file at
once.
"""

from collections.abc import Iterator
from contextlib import ExitStack, contextmanager
from pathlib import Path

from riffle.common.errors import Locked
from riffle.common.locks import lock


@contextmanager
def held(path: Path, wait: bool = False) -> Iterator[bool]:
    """Say whether this run holds path's lock, until the block ends.

    It never waits: a run that finds the lock held has another run doing its work. With
    wait it takes its turn instead, for a lock that guards a moment's work on a file
    every job shares, and always holds it. The lock is ``riffle.common.locks.lock``, so
    the file names the holder.
    """
    with ExitStack() as stack:
        try:
            stack.enter_context(lock(path, wait=wait))
        except Locked:
            yield False
            return
        yield True
