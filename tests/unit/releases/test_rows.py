"""A metagame release of sources that mix in one table.

Each row is gated by the source it is read from.
"""

import json
from datetime import UTC, datetime

import pyarrow as pa
import pyarrow.parquet as pq
import pytest

from riffle.releases import staging
from tests.unit.releases.support import everything, synthetic

AT = datetime(2026, 12, 1, 12, tzinfo=UTC)
REGISTER = {
    "topdeck": {
        "source": "topdeck",
        "redistribute": "yes",
        "attribution": "Tournament data from TopDeck.",
    },
    "melee": {"source": "melee", "redistribute": "no", "show": "yes"},
    "scryfall": {"source": "scryfall", "redistribute": "yes"},
    "mtgo": {
        "source": "mtgo",
        "redistribute": "no",
        "datasets": {"metagame": {"internal": True}},
    },
}


def table(
    key: list[str], origins: dict[str, str] | None = None, **columns
) -> pa.Schema:
    metadata = {
        "key": json.dumps(key),
        "schema_version": "1",
        "description": "A row made by hand.",
    }
    if origins is None:
        metadata["sourced_by"] = "source"
    named = origins or {}
    return pa.schema(
        [
            pa.field(name, kind, metadata={"origin": named.get(name, "riffle")})
            for name, kind in columns.items()
        ],
        metadata=metadata,
    )


def metagame(root) -> str:
    """Keep a build of events from three sources.

    The lists, entries, and matches that follow them are kept too.
    """
    text = pa.string()
    events = table(["event_id"], event_id=text, source=text, name=text)
    events = events.set(
        2, events.field("name").with_metadata({"origin": "mtgo,topdeck"})
    )
    by_event = {"t1": "topdeck", "m1": "mtgo", "s1": "melee"}
    lists = {"lt": "t1", "lm": "m1", "ls": "s1"}
    rows = {
        "events": (
            [
                {"event_id": event, "source": source, "name": f"event {event}"}
                for event, source in by_event.items()
            ],
            events,
            ["topdeck", "mtgo", "melee"],
        ),
        "lists": (
            [{"list_id": each, "event_id": event} for each, event in lists.items()],
            table(["list_id"], {}, list_id=text, event_id=text),
            ["topdeck", "mtgo", "melee"],
        ),
        "entries": (
            [{"list_id": each, "line": 1, "item_id": "bolt"} for each in lists],
            table(["list_id", "line"], {}, list_id=text, line=pa.int32(), item_id=text),
            ["topdeck", "mtgo", "melee", "scryfall"],
        ),
        "archetypes": (
            [
                {"list_id": each, "event_id": event, "archetype": "burn"}
                for each, event in lists.items()
            ],
            table(["list_id"], {}, list_id=text, event_id=text, archetype=text),
            ["topdeck", "mtgo", "melee"],
        ),
        "matches": (
            [{"match_id": f"x{event}", "event_id": event} for event in by_event],
            table(["match_id"], {}, match_id=text, event_id=text),
            ["topdeck", "mtgo", "melee"],
        ),
        "match_games": (
            [{"match_id": f"x{event}", "game_no": 1} for event in by_event],
            table(["match_id", "game_no"], {}, match_id=text, game_no=pa.int32()),
            ["topdeck", "mtgo", "melee"],
        ),
    }
    inputs = [
        {
            "source": source,
            "feed": "events",
            "stamp": "2026-12-01T10:00:00Z",
            "sha256": digit * 64,
        }
        for source, digit in (
            ("topdeck", "1"),
            ("mtgo", "2"),
            ("melee", "3"),
            ("scryfall", "4"),
        )
    ]
    return synthetic(root, "metagame", rows, inputs, AT)


def held(staged: staging.Staged, name: str, column: str) -> list:
    return sorted(
        pq.read_table(staged.path / f"{name}.parquet").column(column).to_pylist()
    )


def test_the_public_release_holds_only_rows_of_releasable_sources_and_what_follows_them(
    at,
):
    made = at.stage(metagame(at.root), "metagame", register=REGISTER)
    (public,) = [each for each in made.staged if each.channel == "latest"]

    assert held(public, "events", "event_id") == ["t1"]
    assert held(public, "lists", "list_id") == ["lt"]
    assert held(public, "entries", "list_id") == ["lt"]
    assert held(public, "archetypes", "list_id") == ["lt"]
    assert held(public, "matches", "match_id") == ["xt1"]
    assert held(public, "match_games", "match_id") == ["xt1"]
    assert not made.refused and not made.left_out


def test_each_list_and_event_released_gets_a_file_of_its_rows_and_a_dropped_one_none(
    at,
):
    made = at.stage(metagame(at.root), "metagame", register=REGISTER)
    (public,) = [each for each in made.staged if each.channel == "latest"]
    lists = json.loads((public.path / "lists" / "lt.json").read_text())
    event = json.loads((public.path / "events" / "t1.json").read_text())

    assert sorted(path.stem for path in (public.path / "lists").glob("*.json")) == [
        "lt"
    ]
    assert sorted(path.stem for path in (public.path / "events").glob("*.json")) == [
        "t1"
    ]
    assert sorted(lists) == ["archetypes", "entries", "lists"]
    assert sorted(event) == ["archetypes", "events", "lists", "matches"]
    assert event["archetypes"] == [
        {"list_id": "lt", "event_id": "t1", "archetype": "burn"}
    ]


def test_a_source_kept_internal_is_named_nowhere_in_the_public_release(at):
    made = at.stage(metagame(at.root), "metagame", register=REGISTER)
    (public,) = [each for each in made.staged if each.channel == "latest"]
    manifest = json.loads((public.path / "manifest.json").read_text())

    assert b"mtgo" not in everything(public)
    assert sorted(each["source"] for each in manifest["permissions"]) == [
        "scryfall",
        "topdeck",
    ]
    assert {each["source"] for each in manifest["attributions"]} == {
        "scryfall",
        "topdeck",
    }
    events = pq.read_schema(public.path / "events.parquet")
    assert events.field("name").metadata[b"origin"] == b"topdeck"


def test_the_rows_of_a_source_that_may_only_be_shown_go_to_the_private_channel(at):
    made = at.stage(metagame(at.root), "metagame", register=REGISTER)
    (private,) = [each for each in made.staged if each.channel == "private"]

    assert held(private, "events", "event_id") == ["s1"]
    assert held(private, "entries", "list_id") == ["ls"]
    assert b"mtgo" not in everything(private) and b"topdeck" not in everything(private)


def test_a_table_s_own_show_only_source_sends_all_its_rows_to_the_private_channel(
    at,
):
    register = REGISTER | {
        "scryfall": {"source": "scryfall", "redistribute": "no", "show": "yes"}
    }

    made = at.stage(metagame(at.root), "metagame", register=register)
    channels = {each.channel: each for each in made.staged}

    assert "entries" not in [
        path.stem for path in channels["latest"].path.glob("*.parquet")
    ]
    assert held(channels["private"], "entries", "list_id") == ["ls", "lt"]


def test_no_releasable_or_showable_source_stages_nothing_and_the_refusal_names_each(
    at,
):
    register = {
        "topdeck": {"source": "topdeck", "redistribute": "no"},
        "melee": {"source": "melee", "redistribute": "no"},
        "scryfall": REGISTER["scryfall"],
        "mtgo": REGISTER["mtgo"],
    }

    with pytest.raises(
        staging.Refused, match="events: melee, topdeck do not let its rows be released"
    ):
        at.stage(metagame(at.root), "metagame", register=register)
