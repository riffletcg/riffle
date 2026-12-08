"""Magic's metagame from mtgo.com's event pages: events, lists, lines, and archetypes.

No player is named.
"""

import json
from datetime import timedelta

import pyarrow.parquet as pq
import pytest
import riffle_core

from riffle import build, curation
from riffle.build import identity, players
from riffle.releases import channels, publishing, signing, staging
from tests.build import events
from tests.build.support import PSEUDONYM_KEY, copied, golden, owned, rows, table
from tests.providers.support import NOW
from tests.unit.releases.support import TRUST, Clock, tagged

CHALLENGE = identity.derive("mtgo_event", events.CHALLENGE)
LEAGUE = identity.derive("mtgo_event", events.LEAGUE)


def metagame(kept: str, **having) -> list[dict]:
    return table(golden()[0], "metagame", kept, **having)


def pseudonym(handle: str) -> str:
    return players.pseudonym(
        "mtgo", riffle_core.normalize_handle(handle).text, PSEUDONYM_KEY.encode()
    )


def test_each_event_is_read_from_the_newest_capture_of_its_page():
    found = {row["event_id"]: row for row in metagame("events")}

    assert {row["name"] for row in found.values()} == {
        "Modern Challenge 32",
        "Pauper League",
    }
    assert (found[CHALLENGE]["format"], found[CHALLENGE]["kind"]) == (
        "modern",
        "challenge",
    )
    assert len(metagame("lists", event_id=CHALLENGE)) == 3


def test_a_list_keeps_where_it_finished_and_a_leagues_lists_went_five_and_oh():
    ranked = sorted(
        (row["rank"], row["wins"], row["losses"])
        for row in metagame("lists", event_id=CHALLENGE)
    )
    (league,) = metagame("lists", event_id=LEAGUE)

    assert ranked == [(1, 7, 1), (2, 6, 2), (3, 5, 2)]
    assert (league["rank"], league["wins"], league["losses"]) == (None, 5, 0)


def test_each_line_is_resolved_to_a_card_through_the_cores_list_reader():
    cards = {
        row["name"]: row["item_id"]
        for row in rows(golden()[0], "items", collectible=True)
    }
    lines = {row["name"]: row["item_id"] for row in metagame("entries")}

    assert (lines["Lightning Bolt"], lines["Sol Ring"]) == (
        cards["Lightning Bolt"],
        cards["Sol Ring"],
    )
    assert lines["Not A Real Card"] is None


def test_a_card_listed_twice_in_one_section_is_one_line_of_both_counts():
    (carol,) = [
        row for row in metagame("lists", event_id=CHALLENGE) if row["rank"] == 3
    ]

    (found,) = metagame("entries", list_id=carol["list_id"], name="Sol Ring")

    assert found["qty"] == 6


def test_a_player_is_a_keyed_pseudonym_the_same_in_every_event():
    found = {row["player_id"] for row in metagame("lists")}

    assert found == {pseudonym(handle) for handle in events.PLAYERS}
    assert len(found) == 3


def test_no_released_table_holds_a_players_handle():
    root, made = golden()
    for kept in made.tables:
        for row in table(root, kept.dataset, kept.table):
            assert not {str(value) for value in row.values()} & set(events.PLAYERS), (
                kept.table
            )


def test_the_private_dataset_alone_keeps_each_handle_beside_its_pseudonym():
    root, _made = owned()

    found = {
        row["handle"]: row["player_id"] for row in table(root, "private", "players")
    }

    assert found == {handle: pseudonym(handle) for handle in events.PLAYERS}


def test_the_players_dataset_goes_to_the_private_bucket_alone_less_an_internal_source(
    monkeypatch,
):
    root = copied(golden()[0], "riffle-players-")
    monkeypatch.setenv(players.KEY, PSEUDONYM_KEY)
    tagged(root, [build.PRIVATE], clock=lambda: NOW + timedelta(minutes=1))
    clock = Clock(NOW + timedelta(hours=1))
    signer = signing.StandIn(TRUST["latest"], clock=clock)
    buckets = root / "buckets"
    publisher = publishing.Publisher(
        public=channels.Folder(buckets / "public", channels.locks(["players"]), clock),
        private=channels.Folder(buckets / "private", {"": 7}, clock),
        signer=signer,
        verifier=signer,
        trust=TRUST,
        clock=clock,
    )

    def staged(register):
        return staging.stage(
            build.CURRENT,
            "players",
            attempts=lambda _source: (),
            root=root,
            register=register,
        )

    (made,) = staged({"mtgo": {"show": "yes"}}).staged
    publishing.publish(made, publisher, root=root)
    held = buckets / "private" / "players" / made.version
    named = pq.read_table(held / "players.parquet").to_pylist()
    (source,) = pq.read_table(held / "player_sources.parquet").to_pylist()

    assert made.channel == staging.PRIVATE_CHANNEL
    assert json.loads((buckets / "private" / "index.json").read_text())["current"] == {
        "players": {"private": made.version}
    }
    assert not (buckets / "public").exists()
    assert {row["handle"] for row in named} == set(events.PLAYERS)
    assert source == {
        "source": "mtgo",
        "show_handle": False,
        "profile_url": "",
        "title": "Magic Online",
        "games": ["mtg"],
    }
    assert "by the handle each source published" in (held / "README.md").read_text()
    with pytest.raises(staging.Refused, match="nothing of players"):
        staged({"mtgo": {"internal": True}})


def test_a_deck_of_a_curated_archetype_is_labelled_by_the_method_and_its_version():
    (alice,) = [
        row for row in metagame("lists", event_id=CHALLENGE) if row["rank"] == 1
    ]

    (label,) = metagame("archetypes", list_id=alice["list_id"])

    assert (label["archetype"], label["method"], label["method_version"]) == (
        "Burn",
        "signature",
        "1",
    )
    assert {row["archetype"] for row in metagame("archetypes")} == {"Burn", "unknown"}


def test_every_event_names_its_source_which_curation_marks_internal_only():
    assert {row["source"] for row in metagame("events")} == {"mtgo"}
    assert curation.sources()["mtgo"]["internal_only"] is True
