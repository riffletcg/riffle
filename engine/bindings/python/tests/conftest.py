"""Give the tests a table to deal games from."""

import json
from pathlib import Path

import pytest

ENGINE = Path(__file__).resolve().parents[3]


@pytest.fixture
def duel():
    """Give a maker of Magic duels of 30-card decks of Mountains and Lightning Bolts.

    The first seat is a person's and the second is played by the policy named,
    ``person`` for a second person.
    """

    def document(item):
        return json.loads(
            (ENGINE / f"behaviours/mtg/{item}.json").read_text(encoding="utf-8")
        )

    def made(second, turns=40):
        deck = [
            {"item_id": "mountain", "count": 16},
            {"item_id": "lightning-bolt", "count": 14},
        ]
        return {
            "seats": [
                {"deck": deck, "plays": {"policy": "person"}},
                {"deck": deck, "plays": {"policy": second}},
            ],
            "behaviours": [document("mountain"), document("lightning-bolt")],
            "turns": turns,
        }

    return made
