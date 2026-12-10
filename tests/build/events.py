"""Made-up event pages of mtgo.com on the two days, deck lists in each page's script.

The first day has a challenge, first served before its lists were ready and whole the
next day, with ranks for every player, a card the catalog does not know, and a deck of
an archetype curation names. The second day has a league, whose page gives no records
because every list it shows went five and oh.
"""

import json
from datetime import datetime

from tests.build.catalog import FIRST, SECOND

CHALLENGE = "modern-challenge-32-2026-12-0112801001"
LEAGUE = "pauper-league-2026-12-0212802002"
PLAYERS = ("Alice_Smith", "bob", "Carol")
"""The handles the pages name, which no released table may hold."""


def _cards(*held: tuple[int, str], sideboard: bool = False) -> list[dict]:
    flag = "true" if sideboard else "false"
    return [
        {"qty": str(qty), "sideboard": flag, "card_attributes": {"card_name": name}}
        for qty, name in held
    ]


def page(data: dict | None) -> bytes:
    """Write an event page as the site serves it, its data, if any, in a script."""
    script = (
        ""
        if data is None
        else f"<script>window.MTGO.decklists.data = {json.dumps(data)};</script>"
    )
    return f"<html><body><h1>Decklists</h1>{script}</body></html>".encode()


def challenge() -> dict:
    """Return the challenge's data: three ranked lists."""
    return {
        "description": "Modern Challenge 32",
        "decklists": [
            {
                "player": "Alice_Smith",
                "loginid": "101",
                "main_deck": _cards(
                    (4, "Lightning Bolt"), (4, "Goblin Guide"), (52, "Mountain")
                ),
                "sideboard_deck": _cards((3, "Fire // Ice"), sideboard=True),
                "wins": {"wins": "7", "losses": "1"},
            },
            {
                "player": "bob",
                "loginid": "102",
                "main_deck": _cards(
                    (4, "Delver of Secrets"), (4, "Lightning Bolt"), (52, "Island")
                ),
                "sideboard_deck": [],
                "wins": {"wins": "6", "losses": "2"},
            },
            {
                "player": "Carol",
                "loginid": "103",
                "main_deck": _cards(
                    (4, "Sol Ring"), (2, "Sol Ring"), (54, "Not A Real Card")
                ),
                "sideboard_deck": [],
                "wins": {"wins": "5", "losses": "2"},
            },
        ],
        "standings": [
            {"loginid": "101", "login_name": "Alice_Smith", "rank": 1},
            {"loginid": "102", "login_name": "bob", "rank": 2},
            {"loginid": "103", "login_name": "Carol", "rank": 3},
        ],
    }


def league() -> dict:
    """Return the league's data: one list, with no record and no ranks."""
    return {
        "description": "Pauper League",
        "decklists": [
            {
                "player": "bob",
                "loginid": "102",
                "main_deck": _cards((4, "Lightning Bolt"), (56, "Mountain")),
                "sideboard_deck": [],
            }
        ],
    }


def captures() -> list[tuple[str, str, str, bytes, datetime]]:
    """Return the two days' page captures: source, feed, address, body, and stamp."""
    base = "https://www.mtgo.com/decklist"
    return [
        (
            "mtgo",
            "index/2026-12",
            "https://www.mtgo.com/decklists/2026/12",
            b"<html></html>",
            FIRST.replace(hour=20),
        ),
        (
            "mtgo",
            f"events/{CHALLENGE}",
            f"{base}/{CHALLENGE}",
            page(None),
            FIRST.replace(hour=20),
        ),
        (
            "mtgo",
            f"events/{CHALLENGE}",
            f"{base}/{CHALLENGE}",
            page(challenge()),
            SECOND.replace(hour=11),
        ),
        (
            "mtgo",
            f"events/{LEAGUE}",
            f"{base}/{LEAGUE}",
            page(league()),
            SECOND.replace(hour=20),
        ),
    ]
