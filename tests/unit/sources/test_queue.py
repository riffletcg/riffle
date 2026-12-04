from datetime import UTC, date, datetime, timedelta

from riffle.sources import queue
from riffle.sources.queue import Owed

NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)
HOUR = timedelta(hours=1)


def owed(day=date(2026, 12, 1), **more) -> Owed:
    return Owed(day=day, found=NOW, **more)


def test_an_item_never_asked_for_is_due_at_once():
    assert owed().due(NOW)


def test_a_failed_item_is_asked_again_at_each_of_the_next_runs_until_its_round_is_over():
    item = owed()
    item.tried(NOW, "partial")
    assert item.warm()
    assert item.due(NOW + timedelta(minutes=5))
    item.tried(NOW, "partial")
    item.tried(NOW, "partial")

    assert not item.warm()
    assert item.rounds == 1
    assert item.asks == 3
    assert not item.due(NOW + timedelta(minutes=5))
    assert item.due(NOW + HOUR)


def test_the_wait_between_rounds_doubles_up_to_a_day_for_a_young_item():
    item = owed()
    waits = []
    for _v in range(8):
        for _w in range(queue.ROUND):
            item.tried(NOW, "partial")
        waits.append(item.retry_at() - NOW)

    assert waits[:4] == [HOUR, 2 * HOUR, 4 * HOUR, 8 * HOUR]
    assert waits[-1] == timedelta(days=1)


def test_an_old_item_is_asked_weekly():
    item = owed(day=date(2026, 9, 1))
    for _v in range(queue.ROUND):
        item.tried(NOW, "empty", miss=True)

    assert item.retry_at() == NOW + timedelta(days=7)
    assert item.misses == 3


def test_a_page_asked_for_within_the_hour_is_ready_and_later_is_not():
    item = owed()
    item.tried(NOW, "partial")

    assert item.ready(NOW + timedelta(minutes=59))
    assert not item.ready(NOW + HOUR)


def test_due_items_are_ordered_ready_first_then_never_asked_then_cold_retries_newest_first():
    ready, cold = owed(day=date(2026, 11, 1)), owed(day=date(2026, 12, 1))
    ready.tried(NOW - timedelta(minutes=10), "partial")
    for _v in range(queue.ROUND):
        cold.tried(NOW - timedelta(days=2), "partial")
    waiting = owed()
    for _v in range(queue.ROUND):
        waiting.tried(NOW, "partial")
    items = {
        "ready": ready,
        "cold": cold,
        "waiting": waiting,
        "old": owed(day=date(2026, 11, 20)),
        "new-2": owed(day=date(2026, 11, 30)),
        "new-10": owed(day=date(2026, 11, 30)),
    }

    assert queue.order(items, NOW) == ["ready", "new-2", "new-10", "old", "cold"]
    by_number = queue.order(items, NOW, rank=lambda key: int(key.rpartition("-")[2]) if "-" in key else 0)
    assert by_number == ["ready", "new-10", "new-2", "old", "cold"]


def test_never_asked_items_can_be_taken_from_the_newest_and_oldest_in_turn():
    items = {f"e{day}": owed(day=date(2026, 11, day)) for day in range(1, 6)}

    assert queue.order(items, NOW, oldest_first=True) == ["e1", "e5", "e2", "e4", "e3"]
    assert queue.order(items, NOW, oldest_first=False) == ["e5", "e1", "e4", "e2", "e3"]
