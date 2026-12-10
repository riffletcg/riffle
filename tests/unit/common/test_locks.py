import multiprocessing
import os
import queue as queues

import pytest

from riffle.common.errors import Locked
from riffle.common.locks import lock


def _try(path, queue, wait=False):
    try:
        with lock(path, wait=wait):
            queue.put("held")
    except Locked as e:
        queue.put(str(e))


def test_a_second_run_does_not_wait_and_is_told_who_holds_the_lock(tmp_path):
    path = tmp_path / "jobs" / "collect.lock"
    queue = multiprocessing.get_context("spawn").Queue()
    with lock(path):
        other = multiprocessing.get_context("spawn").Process(
            target=_try, args=(path, queue)
        )
        other.start()
        other.join(30)
        said = queue.get(timeout=30)
    assert (
        said
        == f"{path} is locked by process {os.getpid()}: another run is doing this work"
    )


def test_a_lock_is_free_again_once_its_block_ends(tmp_path):
    path = tmp_path / "collect.lock"
    with lock(path):
        pass
    with lock(path):
        assert path.read_text() == f"{os.getpid()}\n"


def test_a_lock_is_released_when_its_block_raises(tmp_path):
    path = tmp_path / "collect.lock"
    with pytest.raises(RuntimeError), lock(path):
        raise RuntimeError("the job failed")
    with lock(path):
        pass


def test_a_run_told_to_wait_takes_the_lock_once_its_holder_lets_go(tmp_path):
    path = tmp_path / "jobs" / "shared.lock"
    queue = multiprocessing.get_context("spawn").Queue()
    with lock(path):
        other = multiprocessing.get_context("spawn").Process(
            target=_try, args=(path, queue, True)
        )
        other.start()
        with pytest.raises(queues.Empty):
            queue.get(timeout=1)
    assert queue.get(timeout=30) == "held"
    other.join(30)
