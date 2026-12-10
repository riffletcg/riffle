"""Made-up captures of Flesh and Blood's card data set on two days.

They are written by hand in its shape.

The names, ids, and numbers are invented; no card's text is copied. The cards cover what
makes the game's catalog hard: a pitch triplet, three cards of one name; a card printed
in Alpha and Unlimited with the same art; a card printed in three art variations; a
token; an equipment card and a weapon with no pitch; a card banned in Classic
Constructed; and a hero who becomes a Living Legend between the first day and the
second, when a printing is added.
"""

import json
import shutil
from datetime import UTC, datetime, timedelta
from pathlib import Path

from tests.build import catalog

FIRST = datetime(2026, 12, 1, 6, 0, tzinfo=UTC)
SECOND = FIRST + timedelta(days=1)
BASE = "https://raw.githubusercontent.com/the-fab-cube/flesh-and-blood-cards/main/json/english"
STORE = Path(__file__).parents[1] / "fixtures" / "captures" / "fab"
"""The two days as a capture store kept in the repository.

``python -m tests.build.fab`` builds it again."""

FORMATS = ("cc", "blitz", "commoner", "ll")
TRIPLET = "Ember Strike"
HERO = "Aria, Edge of Dawn"


def printing(
    card_id: str, edition: str, foiling: str = "S", art: tuple[str, ...] = (), **more
) -> dict:
    """Write one printing in one foiling, as the data set gives it."""
    key = "-".join((card_id, edition, foiling, *art))
    said = {
        "unique_id": f"p-{key}",
        "id": card_id,
        "set_id": card_id[:3],
        "edition": edition,
        "foiling": foiling,
        "rarity": "C",
        "artists": ["A. Painter"],
        "art_variations": list(art),
        "flavor_text_plain": "",
        "image_url": f"https://images.example/{key}.png",
        "tcgplayer_product_id": "",
    }
    return said | more


def card(
    key: str,
    name: str,
    types: list[str],
    printings: list[dict],
    pitch: str = "",
    **more,
) -> dict:
    """Write one card as the data set gives it.

    It is legal in every format unless said otherwise.
    """
    said = {
        "unique_id": f"c-{key}",
        "name": name,
        "pitch": pitch,
        "cost": "1" if pitch else "",
        "power": "",
        "defense": "",
        "health": "",
        "intelligence": "",
        "types": types,
        "card_keywords": [],
        "functional_text_plain": "",
        "type_text": " ".join(types),
        "played_horizontally": False,
        **{f"{each}_legal": True for each in FORMATS},
        **{f"{each}_banned": False for each in FORMATS},
        "printings": printings,
    }
    return said | more


def cards(day: datetime) -> list[dict]:
    """Return the card file as it was on a day."""
    attack = ["Generic", "Action", "Attack"]
    found = [
        card(
            "ember-red",
            TRIPLET,
            attack,
            [
                printing("TST001", "A"),
                printing("TST001", "U"),
                printing("TST001", "U", "R"),
            ],
            pitch="1",
            power="4",
            defense="2",
        ),
        card(
            "ember-yellow",
            TRIPLET,
            attack,
            [printing("TST002", "A")],
            pitch="2",
            power="3",
            defense="2",
        ),
        card(
            "ember-blue",
            TRIPLET,
            attack,
            [printing("TST003", "A")],
            pitch="3",
            power="2",
            defense="2",
        ),
        card(
            "hero",
            HERO,
            ["Light", "Warrior", "Hero"],
            [printing("TST010", "F", rarity="T")],
            health="40",
            intelligence="4",
            cc_living_legend=day >= SECOND,
        ),
        card(
            "wing",
            "Gilded Wing",
            ["Light", "Warrior", "Action"],
            [
                printing("TST020", "F", rarity="R"),
                printing("TST020", "F", "R", ("EA",), rarity="R"),
                printing("TST020", "F", "C", ("AA",), rarity="M"),
            ],
            pitch="2",
        ),
        card(
            "spark",
            "Spark",
            ["Generic", "Token", "Aura"],
            [printing("TST030", "N", rarity="T")],
        ),
        card(
            "overreach",
            "Overreach",
            ["Generic", "Instant"],
            [printing("TST040", "F")],
            pitch="3",
            cc_banned=True,
        ),
        card(
            "gauntlet",
            "Plated Gauntlet",
            ["Generic", "Equipment", "Arms"],
            [printing("TST050", "F")],
            defense="1",
        ),
        card(
            "saber",
            "Steel Saber",
            ["Warrior", "Weapon", "Sword", "1H"],
            [printing("TST060", "F")],
            power="2",
        ),
    ]
    if day >= SECOND:
        found[4]["printings"].append(printing("TST020", "F", "S", ("FA",), rarity="L"))
    return found


def sets() -> list[dict]:
    """Return the set file: one set, with when each of its editions came out."""
    editions = [
        ("A", "2026-01-09"),
        ("U", "2026-03-06"),
        ("F", "2026-05-01"),
        ("N", "2026-05-01"),
    ]
    return [
        {
            "unique_id": "s-tst",
            "id": "TST",
            "name": "Test Set",
            "printings": [
                {
                    "unique_id": f"s-tst-{edition}",
                    "edition": edition,
                    "initial_release_date": released,
                }
                for edition, released in editions
            ],
        }
    ]


def body(rows: list[dict]) -> bytes:
    """Write rows as the data set's file, a list of them."""
    return json.dumps(rows, indent=1).encode()


def captures() -> list[tuple[str, str, str, bytes, datetime]]:
    """Return every capture of the two days.

    Each gives its source, feed, address, body, and stamp.
    """
    return [
        (
            "fabcube",
            "set/english",
            f"{BASE}/set.json",
            body(sets()),
            FIRST - timedelta(minutes=5),
        ),
        *(
            ("fabcube", "card/english", f"{BASE}/card.json", body(cards(day)), day)
            for day in (FIRST, SECOND)
        ),
    ]


if __name__ == "__main__":
    shutil.rmtree(STORE, ignore_errors=True)
    catalog.store(STORE, captures())
