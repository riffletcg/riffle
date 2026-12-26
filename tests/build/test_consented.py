"""The consented feeds in a build: the reading the store keeps whole, and no other.

Each test keeps pages of the feeds as private captures, an hour a reading, and builds
the staging models and the shared results over them alone.
"""

from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle import build, captures
from riffle.build import loading, parsing, project
from riffle.captures import places
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files
from tests.build.support import scratch
from tests.providers.test_consented import LISTS, PLAY, ROW, page
from tests.unit.captures.support import fetched

AT = datetime(2026, 12, 1, 18, tzinfo=UTC)
WITHDRAWN = "e" * 64
LISTED = {
    "kind": "list",
    "schema_version": "1.0.0",
    "text_version": "2026-12",
    "contributor": "a" * 64,
    "fields": {
        "game_id": "mtg",
        "kind": "deck",
        "format": "premodern",
        "entries": [
            {"count": 4, "name": "Lightning Bolt", "section": "main", "item_id": "bolt"}
        ],
    },
    "shared_at": "2026-12-01T17:00:00Z",
}


def results(*contributors: str) -> list[dict]:
    return [ROW | {"contributor": contributor} for contributor in contributors]


def stored(*readings: list[bytes]) -> Path:
    """Keep each reading of the play feed, its pages a minute apart, and one list."""
    root = scratch("riffle-consented-")
    with Writer(files.layout(root), "consented", places.PRIVATE, COLLECTOR) as writer:
        writer.exchange("lists", fetched(LISTS, page([LISTED]), AT), AT, AT)
        for hours, pages in enumerate(readings):
            for number, body in enumerate(pages):
                at = AT + timedelta(hours=hours, minutes=number)
                feed = "play" if number == 0 else f"play/{number + 1}"
                writer.exchange(feed, fetched(PLAY, body, at), at, at)
    return root


def built(root: Path, relation: str = "int_metagame__shared_games") -> list[dict]:
    """Build the consented models over a store's captures; return a relation's rows."""
    work = scratch("riffle-consented-build-")
    database = work / "made.duckdb"
    feeds = build.declared().feeds
    parsed = tuple(
        parsing.parse(captures.captures("consented", root=root), feeds, root=root)
    )
    with loading.prepared(database) as held:
        loading.inputs(held, feeds, parsed)
        loading.run(held, AT, {}, [])
    project.run(
        work,
        database,
        {},
        project.Chosen(("+int_metagame__shared_games", "stg_consented__lists__v1")),
    )
    with loading.connect(database) as held:
        return held.sql(f"select * from {relation}").to_arrow_table().to_pylist()


def test_a_shared_list_and_a_shared_result_reach_their_staging_models_as_served():
    root = stored([page(results("b" * 64))])

    (listed,) = built(root, "stg_consented__lists__v1")
    (result,) = built(root)

    assert (listed["contributor"], listed["list_kind"], listed["format"]) == (
        "a" * 64,
        "deck",
        "premodern",
    )
    assert listed["entries"] == LISTED["fields"]["entries"]
    assert (result["table_kind"], result["result"], result["games_won"]) == (
        "match",
        "win",
        2,
    )
    assert result["text_version"] == "2026-12"


def test_the_build_reads_the_whole_reading_and_not_a_later_one_cut_short():
    """A run that stops short keeps its pages until a whole reading replaces them."""
    whole = [page(results("a" * 64, WITHDRAWN), "p2"), page(results("b" * 64))]
    short = [page(results("a" * 64), "p2")]

    shared = built(stored(whole, short))

    assert sorted(row["contributor"] for row in shared) == [
        "a" * 64,
        "b" * 64,
        WITHDRAWN,
    ]


def test_once_a_whole_reading_prunes_the_one_before_a_withdrawn_result_is_gone():
    before = [page(results("a" * 64, WITHDRAWN), "p2"), page(results("b" * 64))]
    root = stored(before, [page(results("a" * 64, "b" * 64))])
    with Writer(files.layout(root), "consented", places.PRIVATE, COLLECTOR) as writer:
        writer.prune("play", AT + timedelta(hours=1))

    shared = built(root)

    assert sorted(row["contributor"] for row in shared) == ["a" * 64, "b" * 64]


def test_a_whole_reading_with_no_rows_shares_nothing_now():
    root = stored([page(results("a" * 64))], [page([])])
    with Writer(files.layout(root), "consented", places.PRIVATE, COLLECTOR) as writer:
        writer.prune("play", AT + timedelta(hours=1))

    assert built(root) == []
