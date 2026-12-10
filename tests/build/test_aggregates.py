"""Each archetype's lists, matchups, and cards over spans of days; each list's cards.

Matches come from no source collected yet, so the aggregates are also built alone over
tables made up here, from three sources, in the shape their contracts give.
"""

import json
from datetime import UTC, date, datetime

import pyarrow as pa
import pyarrow.parquet as pq
import pytest

from riffle import build
from riffle.build import contracts, loading, project
from riffle.releases import rowgate
from tests.build.support import golden, rows, table

RELEASED = {model.name: model for model in build.declared().released()}
AGGREGATES = (
    "archetype_counts",
    "archetype_matchups",
    "archetype_cards",
    "archetype_card_copies",
)
# Naive, as a build keeps its times.
STAMP = datetime(2026, 12, 1, 20)  # noqa: DTZ001
EVENTS = {
    "new": ("topdeck", date(2026, 12, 1)),
    "edge": ("topdeck", date(2026, 11, 2)),
    "old": ("topdeck", date(2026, 11, 1)),
    "other": ("melee", date(2026, 10, 1)),
    "online": ("mtgo", date(2026, 12, 1)),
}
"""Three events of one source, on the day of the build, 29 days before it, and 30; one
of another source two months before; and one of a source whose results may not be made
into win rates."""
LISTS = {
    "burn-1": ("new", "Burn", 2, 5, "p1"),
    "burn-2": ("new", "Burn", 1, 6, "p2"),
    "elves-1": ("new", "Elves", 3, 4, "p3"),
    "burn-3": ("edge", "Burn", 1, 7, "p1"),
    "elves-2": ("old", "Elves", 1, 8, "p4"),
    "burn-4": ("other", "Burn", 1, 5, "p5"),
    "burn-5": ("online", "Burn", 1, 5, "p6"),
    "elves-3": ("online", "Elves", 2, 4, "p7"),
}
"""Each list's event, archetype, place, wins, and player."""
MATCHES = [
    ("burn-1", "elves-1", "a"),
    ("elves-1", "burn-2", "a"),
    ("burn-1", "burn-2", "b"),
    ("burn-2", "elves-1", "draw"),
    ("burn-5", "elves-3", "a"),
]
LINES = [
    ("burn-1", "Lightning Bolt", 4),
    ("burn-2", "Lightning Bolt", 3),
    ("burn-2", "Bolt", 1),
    ("burn-3", "Lightning Bolt", 2),
    ("burn-4", "Lightning Bolt", 4),
]
"""The lines of the lists, every one naming one card; one list names it two ways."""


def made_up(name: str, held: list[dict]) -> pa.Table:
    """Write rows in a table contract's shape, with times kept as a build keeps them."""
    schema = contracts.schema(RELEASED[name])
    fields = [
        field.with_type(pa.timestamp("us"))
        if pa.types.is_timestamp(field.type)
        else field
        for field in schema
    ]
    return pa.Table.from_pylist(
        [{"game_id": "mtg", "updated_at": STAMP} | row for row in held],
        schema=pa.schema(fields),
    )


@pytest.fixture(scope="module")
def made(tmp_path_factory) -> tuple:
    """Build the aggregates alone over the made-up tables, in their own database."""
    scratch = tmp_path_factory.mktemp("aggregates")
    database = scratch / "made.duckdb"
    given = {
        "events": [
            {"event_id": event, "source": source, "format": "modern", "date": day}
            for event, (source, day) in EVENTS.items()
        ],
        "lists": [
            {
                "list_id": each,
                "event_id": event,
                "rank": rank,
                "wins": wins,
                "player_id": player,
            }
            for each, (event, _archetype, rank, wins, player) in LISTS.items()
        ],
        "archetypes": [
            {"list_id": each, "event_id": event, "archetype": archetype}
            for each, (event, archetype, *_v) in LISTS.items()
        ],
        "matches": [
            {
                "match_id": f"m{at}",
                "event_id": LISTS[a][0],
                "list_a": a,
                "list_b": b,
                "result": result,
            }
            for at, (a, b, result) in enumerate(MATCHES)
        ],
        "entries": [
            {
                "list_id": each,
                "section": "main",
                "line": at,
                "name": name,
                "qty": qty,
                "item_id": "bolt",
            }
            for at, (each, name, qty) in enumerate(LINES)
        ],
        "items": [{"item_id": "bolt", "name": "Lightning Bolt"}],
    }
    with loading.prepared(database) as held:
        loading.run(held, STAMP.replace(tzinfo=UTC), {}, [])
        held.execute("create schema curation")
        held.execute(
            "create table curation.sources as select * from (values ('topdeck', true), "
            "('melee', true), ('mtgo', false)) as sources (source, win_rates)"
        )
        for name, given_rows in given.items():
            held.register("made", made_up(name, given_rows))
            held.execute(f"create table {name} as select * from made")
            held.unregister("made")
    project.run(
        scratch / "dbt",
        database,
        {},
        project.Chosen(("int_metagame__spans", *AGGREGATES)),
    )
    return scratch / "dbt", database


@pytest.fixture(scope="module")
def aggregated(made) -> dict[str, list[dict]]:
    """Read every row of each aggregate."""
    with loading.connect(made[1]) as held:
        return {
            name: held.sql(f"select * from {name}").to_arrow_table().to_pylist()
            for name in AGGREGATES
        }


def having(found: list[dict], **values) -> list[dict]:
    return [
        row
        for row in found
        if all(row[column] == value for column, value in values.items())
    ]


def test_every_span_counts_back_from_the_build_s_day_inclusive_for_every_source(
    aggregated,
):
    counts = aggregated["archetype_counts"]

    (burn,) = having(counts, source="topdeck", days=30, archetype="Burn")
    (elves,) = having(counts, source="topdeck", days=30, archetype="Elves")
    (wider,) = having(counts, source="topdeck", days=90, archetype="Elves")
    (every,) = having(counts, source="topdeck", days=0, archetype="Elves")
    (other,) = having(counts, source="melee", days=90, archetype="Burn")

    assert (burn["since"], burn["until"], burn["lists"], elves["lists"]) == (
        date(2026, 11, 2),
        STAMP.date(),
        3,
        1,
    )
    assert (wider["lists"], every["since"], every["until"]) == (
        2,
        date(2026, 11, 1),
        STAMP.date(),
    )
    assert (other["since"], other["until"], other["lists"]) == (
        date(2026, 9, 3),
        STAMP.date(),
        1,
    )
    assert having(counts, source="melee", days=30) == []


def test_a_count_over_all_events_may_lose_no_row_and_one_over_recent_days_may_lose_half(
    made, aggregated
):
    scratch, database = made
    counts = aggregated["archetype_counts"]
    every = len(having(counts, days=0))
    gates = {
        "gates": {
            "metagame_count_rows_lost": {"threshold": 0.5},
            "metagame_alltime_rows_lost": {},
        }
    }

    def failing(rolling: int, all_time: int) -> set[str]:
        with loading.connect(database) as held:
            before = {("metagame", "archetype_counts"): rolling + all_time}
            loading.run(
                held,
                STAMP.replace(tzinfo=UTC),
                before,
                [],
                dict.fromkeys(before, all_time),
            )
        found = project.tested(
            scratch, database, gates, project.Chosen(("archetype_counts",))
        )
        return {each.id.split(".")[2] for each in found if each.status != "pass"}

    rolling = len(counts) - every
    assert failing(rolling, every) == set()
    assert failing(rolling, every + 1) == {
        "keeps_rows_archetype_counts_metagame_alltime_rows_lost__all_time"
    }
    assert failing(2 * rolling, every) == set()
    assert failing(2 * rolling + 1, every) == {
        "keeps_rows_archetype_counts_metagame_count_rows_lost__rolling"
    }


def test_an_archetype_counts_its_players_once_and_finishes_best_by_place_then_wins(
    aggregated,
):
    (burn,) = having(
        aggregated["archetype_counts"], source="topdeck", days=30, archetype="Burn"
    )
    best = (burn["best_list_id"], burn["best_rank"], burn["best_wins"])

    assert (burn["players"], best) == (2, ("burn-3", 1, 7))


def test_a_match_counts_from_both_sides_and_a_mirror_once_as_a_win(aggregated):
    found = {
        (row["archetype"], row["opponent"]): (row["wins"], row["losses"], row["draws"])
        for row in having(aggregated["archetype_matchups"], source="topdeck", days=30)
    }

    assert found == {
        ("Burn", "Elves"): (1, 1, 1),
        ("Elves", "Burn"): (1, 1, 1),
        ("Burn", "Burn"): (1, 0, 0),
    }


def test_a_source_barred_from_win_rates_is_counted_and_gives_no_matchup(
    aggregated,
):
    assert having(aggregated["archetype_counts"], source="mtgo", days=30)
    assert having(aggregated["archetype_matchups"], source="mtgo") == []


def test_an_archetypes_card_is_counted_by_lists_and_by_copies_its_lines_added_up(
    aggregated,
):
    copies = having(
        aggregated["archetype_card_copies"], source="topdeck", days=30, archetype="Burn"
    )
    (card,) = having(
        aggregated["archetype_cards"], source="topdeck", days=30, archetype="Burn"
    )

    assert {row["copies"]: row["lists"] for row in copies} == {4: 2, 2: 1}
    assert (card["name"], card["item_id"], card["lists"], card["copies"]) == (
        "Lightning Bolt",
        "bolt",
        3,
        10,
    )
    assert card["mean_copies"] == pytest.approx(10 / 3)


def metagame(kept: str, **values) -> list[dict]:
    return table(golden()[0], "metagame", kept, **values)


def test_the_built_metagame_counts_each_archetype_of_each_format_in_every_span():
    counts = metagame("archetype_counts", format="modern", days=30)
    (alice,) = [row for row in metagame("lists") if row["rank"] == 1]

    assert {row["archetype"]: row["lists"] for row in counts} == {
        "Burn": 1,
        "unknown": 2,
    }
    assert {row["days"] for row in metagame("archetype_counts")} == {0, 30, 90, 365}
    assert [row["best_list_id"] for row in counts if row["archetype"] == "Burn"] == [
        alice["list_id"]
    ]


def test_a_lists_cards_carry_the_card_s_type_and_cost_and_none_where_no_card_is_known():
    root = golden()[0]
    (split,) = metagame("list_cards", name="Fire // Ice")
    front = {row["face"]: row for row in rows(root, "faces", item_id=split["item_id"])}[
        0
    ]
    (magic,) = rows(root, "mtg_cards", item_id=split["item_id"])
    (unknown,) = metagame("list_cards", name="Not A Real Card")

    assert (split["type_line"], split["cost"], split["cost_value"]) == (
        front["type_line"],
        magic["mana_cost"],
        magic["mana_value"],
    )
    assert (
        unknown["item_id"],
        unknown["type_line"],
        unknown["cost"],
        unknown["cost_value"],
    ) == (None,) * 4
    assert len(metagame("list_cards")) == len(metagame("entries"))


def test_aggregates_are_gated_by_rows_source_and_list_cards_and_match_games_follow():
    root, made = golden()
    schemas = {
        model.table: pq.read_schema(
            build.where(made.id, "metagame", model.table, root=root)
        )
        for model in RELEASED.values()
        if model.dataset == "metagame"
    }

    followed = rowgate.follows(schemas)

    assert {name: followed[name] for name in AGGREGATES} == dict.fromkeys(
        AGGREGATES, ()
    )
    assert (followed["list_cards"], followed["match_games"]) == (
        ("lists",),
        ("events",),
    )


def test_a_matchs_result_is_one_of_the_two_lists_or_a_draw():
    kept = json.loads(
        (golden()[1].path / "dbt" / "manifest.json").read_text(encoding="utf-8")
    )

    (tested,) = [
        node["test_metadata"]["kwargs"]["values"]
        for node in kept["nodes"].values()
        if node["resource_type"] == "test"
        and node.get("column_name") == "result"
        and node["test_metadata"]["name"] == "in_domain"
        and "model.riffle.matches" in node["depends_on"]["nodes"]
    ]

    assert tested == ["a", "b", "draw"]
