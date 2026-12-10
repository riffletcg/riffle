"""riffle meta: the MTGO metagame the trickle keeps, as a table or one JSON document."""

from datetime import UTC, datetime

import pytest

import riffle.ingest.mtgo.pages as ingest_mtgo_pages
import riffle.ingest.mtgo.storage as ingest_mtgo_storage
from riffle import times
from tests.cli.conftest import document, lines, riffle
from tests.ingest.mtgo.test_mtgo import CHALLENGE, STORED_SLUG


@pytest.fixture(autouse=True)
def stored(monkeypatch):
    """One Modern challenge kept, read two days after it was played."""
    monkeypatch.setattr(times, "now", lambda: datetime(2026, 9, 20, 12, tzinfo=UTC))
    ingest_mtgo_storage.save(ingest_mtgo_pages.parse_event(STORED_SLUG, CHALLENGE))


def test_the_most_played_cards_are_listed_and_given_as_a_document():
    shown = lines("meta", "cards", "--top", "1")
    said = document("meta", "cards", "--board", "side")

    assert shown[0] == "2 decks (2 distinct lists) from 1 events"
    assert shown[-1].split() == ["2", "100%", "2.5", "1", "1", "Lightning", "Bolt"]
    assert (said["decks"], said["events"]) == (2, 1)
    assert [(each["name"], each["share"]) for each in said["cards"]] == [
        ("Fire/Ice", 0.5),
        ("Lightning Bolt", 0.5),
    ]


def test_the_stored_decks_are_listed_and_given_as_a_document():
    shown = lines("meta", "decks", "-k", "challenge")
    [said] = document("meta", "decks", "--player", "alice")

    assert [line.split()[-1] for line in shown] == [STORED_SLUG, STORED_SLUG]
    assert (said["event"], said["player"], said["rank"]) == (STORED_SLUG, "alice", 1)


def test_a_list_is_written_where_asked(tmp_path):
    out = tmp_path / "alice.txt"

    assert lines("meta", "show", STORED_SLUG, "ALICE", "-o", out) == [f"wrote {out}"]
    assert out.read_text(encoding="utf-8").startswith("4 Thoughtseize\n")
    assert riffle("meta", "show", STORED_SLUG, "dave").exit_code == 2


def test_no_events_in_the_days_asked_ends_in_one_line_and_a_wrong_format_is_refused():
    assert lines("meta", "cards", "-f", "pioneer", code=1) == [
        "no stored pioneer events in the last 14 days — see what's owed: riffle mtgo "
        "status"
    ]
    assert riffle("meta", "decks", "-f", "nonesuch").exit_code == 2
