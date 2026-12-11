"""The golden build: the committed store built twice, to the same digests.

Each build runs in a process of its own.
"""

import json
import os
import subprocess
import sys
from datetime import timedelta
from pathlib import Path

import pytest

from riffle.build import players
from riffle.captures import reading
from riffle.common import times
from tests.build import catalog, owner
from tests.build.support import PSEUDONYM_KEY, copied, golden
from tests.providers.support import NOW

# One build in a process that has made nothing before: the tables, each with its two
# digests.
BUILD = """
import json, sys
from pathlib import Path
from riffle import build
from riffle.common import times

made = build.build(root=Path(sys.argv[1]), clock=lambda: times.parse(sys.argv[2]))
said = [
    [each.dataset, each.table, each.rows, each.sha256, each.content_sha256]
    for each in made.tables
]
print(json.dumps(said))
"""
ROWS = {
    "archetype_card_copies": 44,
    "archetype_cards": 44,
    "archetype_counts": 12,
    "archetypes": 4,
    "booster_sheets": 5,
    "booster_slots": 5,
    "cards": 25,
    "condition_mappings": 4,
    "condition_scales": 10,
    "contents": 8,
    "currencies": 3,
    "entries": 11,
    "events": 2,
    "external_ids": 98,
    "faces": 32,
    "formats": 28,
    "games": 4,
    "illustrations": 8,
    "item_translations": 5,
    "items": 25,
    "legalities": 225,
    "legality_history": 226,
    "list_cards": 11,
    "lists": 4,
    "merges": 1,
    "mtg_cards": 25,
    "mtg_printings": 34,
    "prices": 37,
    "printed_faces": 42,
    "printings": 34,
    "products": 38,
    "relations": 7,
    "rulings": 2,
    "sealed": 4,
    "search_items": 25,
    "search_names": 44,
    "search_printings": 32,
    "sets": 8,
    "text_history": 33,
    "vendors": 6,
}


def built(at, store: Path = catalog.STORE) -> list[list]:
    """Build a copy of a committed store in a new process.

    Return what it said of each table.
    """
    root = copied(store, "riffle-fresh-")
    # The same key the build in this process is made with, so each player is the same
    # pseudonym.
    ran = subprocess.run(
        [sys.executable, "-c", BUILD, str(root), times.stamp(at)],
        capture_output=True,
        text=True,
        check=False,
        env=os.environ | {players.KEY: PSEUDONYM_KEY},
    )
    assert ran.returncode == 0, ran.stderr
    return json.loads(ran.stdout.splitlines()[-1])


@pytest.fixture(scope="module")
def twice():
    """The same store built in two processes, an hour apart."""
    return built(NOW), built(NOW + timedelta(hours=1))


def test_two_builds_in_fresh_processes_have_the_same_digest_of_every_tables_bytes(
    twice,
):
    first, second = twice

    assert len(first) == 80
    assert [each[:4] for each in first] == [each[:4] for each in second]


def test_two_builds_in_fresh_processes_have_the_same_digest_of_every_tables_content(
    twice,
):
    first, second = twice

    assert [(each[1], each[4]) for each in first] == [
        (each[1], each[4]) for each in second
    ]
    assert all(len(each[3]) == len(each[4]) == 64 for each in first)


def test_a_build_in_this_process_is_the_same_as_one_in_a_process_of_its_own(twice):
    here = golden()[1]

    assert [
        [each.dataset, each.table, each.rows, each.sha256, each.content_sha256]
        for each in here.tables
    ] == twice[0]


def test_the_golden_build_has_the_rows_the_committed_store_gives(twice):
    assert {each[1]: each[2] for each in twice[0] if each[2]} == ROWS


def held(root) -> list[tuple]:
    """List what a store holds: each capture's source, feed, time, and digest.

    The owner's files are listed too.
    """
    sources = sorted(
        {source for source, *_rest in catalog.captures()}
        | {source for source, *_rest in owner.captures()}
    )
    return [
        (each.source, each.feed, each.stamp, each.sha256)
        for source in sources
        for each in reading.captures(source, root=root)
    ]


def test_the_committed_store_holds_the_captures_its_generator_writes(tmp_path):
    catalog.store(tmp_path)

    assert held(catalog.STORE) == held(tmp_path)
    assert len(held(tmp_path)) == len(catalog.captures()) + len(owner.captures())
