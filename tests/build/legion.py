"""Made-up captures of Star Wars: Legion's four files on two days.

They are written by hand in the files' shape.

A few units and upgrades go by the names their cards print, so a list reads as a player
writes it; every number is invented, and no rules text is copied. The files hold units
of two factions with their statistics, weapons, and upgrade bars, a weapon two units
share, upgrades restricted to one unit, two dated points documents that price one unit
and one upgrade differently, and the kits that build the units. On the second day only
the points file has changed, so it alone is captured again, now with the second
document.
"""

import json
import shutil
from datetime import UTC, date, datetime, timedelta
from pathlib import Path

from tests.build import catalog

FIRST = datetime(2026, 12, 1, 7, 0, tzinfo=UTC)
SECOND = FIRST + timedelta(days=1)
JANUARY, JUNE = date(2026, 1, 15), date(2026, 6, 1)
BASE = "https://legion.invalid"
STORE = Path(__file__).parents[1] / "fixtures" / "captures" / "legion"
"""The two days as a capture store kept in the repository.

Running ``python -m tests.build.legion`` makes it again."""

RIFLE = {
    "name": "E-11 Blaster Rifle",
    "range_min": 1,
    "range_max": 3,
    "black": 1,
    "keywords": [],
}


def unit(
    title: str, faction: str, rank: str, miniatures: int, bar: list[str], **more
) -> dict:
    """Write one unit as its card prints it."""
    said = {
        "title": title,
        "subtitle": None,
        "faction": faction,
        "rank": rank,
        "unique": False,
        "miniatures": miniatures,
        "keywords": [],
        "upgrade_bar": bar,
        "stats": {
            "wounds": 1,
            "courage": 1,
            "speed": 2,
            "defense": "white",
            "surge_attack": None,
        },
        "weapons": [RIFLE],
    }
    return said | more


TROOPER_BAR = ["heavy weapon", "personnel", "gear", "grenades"]
UNITS = [
    unit(
        "Darth Vader",
        "empire",
        "commander",
        1,
        ["force", "force", "force"],
        subtitle="Dark Lord of the Sith",
        unique=True,
        stats={
            "wounds": 8,
            "courage": None,
            "speed": 1,
            "defense": "red",
            "surge_attack": None,
        },
        weapons=[
            {
                "name": "Lightsaber",
                "range_min": 0,
                "range_max": 0,
                "red": 6,
                "keywords": ["Pierce 3"],
            }
        ],
    ),
    unit(
        "Stormtroopers",
        "empire",
        "corps",
        4,
        TROOPER_BAR,
        stats={"wounds": 1, "courage": 1, "speed": 2, "defense": "red"},
    ),
    unit("Snowtroopers", "empire", "corps", 4, TROOPER_BAR),
    unit(
        "Rebel Troopers",
        "rebels",
        "corps",
        4,
        TROOPER_BAR,
        weapons=[
            {"name": "A-280 Blaster Rifle", "range_min": 1, "range_max": 3, "white": 1}
        ],
    ),
]


def upgrade(name: str, kind: str, restricted: list[str] | None = None, **more) -> dict:
    """Write one upgrade card."""
    return {
        "name": name,
        "type": kind,
        "unique": False,
        "restricted_to": restricted,
        "keywords": [],
    } | more


UPGRADES = [
    upgrade("Force Choke", "force"),
    upgrade("Saber Throw", "force"),
    upgrade(
        "DLT-19 Stormtrooper",
        "heavy weapon",
        ["Stormtroopers"],
        adds_miniature=True,
        weapons=[
            {"name": "DLT-19 Heavy Blaster", "range_min": 1, "range_max": 4, "black": 2}
        ],
    ),
    upgrade("Flametrooper", "heavy weapon", ["Snowtroopers"], adds_miniature=True),
    upgrade("Targeting Scopes", "gear"),
    upgrade("Frag Grenades", "grenades"),
]


def points(day: datetime) -> list[dict]:
    """Return the points file: the January document.

    From the second day, it holds the June one too.
    """
    january = {
        "document": JANUARY.isoformat(),
        "title": "Points Update, January",
        "units": [
            {
                "title": "Darth Vader",
                "subtitle": "Dark Lord of the Sith",
                "points": 190,
            },
            {"title": "Stormtroopers", "subtitle": None, "points": 44},
            {"title": "Snowtroopers", "subtitle": None, "points": 40},
            {"title": "Rebel Troopers", "subtitle": None, "points": 40},
        ],
        "upgrades": [
            {"type": "force", "name": "Force Choke", "points": 5},
            {"type": "force", "name": "Saber Throw", "points": 5},
            {"type": "heavy weapon", "name": "DLT-19 Stormtrooper", "points": 24},
            {"type": "heavy weapon", "name": "Flametrooper", "points": 20},
            {"type": "gear", "name": "Targeting Scopes", "points": 4},
            {"type": "grenades", "name": "Frag Grenades", "points": 2},
        ],
    }
    june = json.loads(json.dumps(january)) | {
        "document": JUNE.isoformat(),
        "title": "Points Update, June",
    }
    june["units"][1]["points"] = 46
    june["upgrades"][2]["points"] = 20
    return [january, june] if day >= SECOND else [january]


KITS = [
    {
        "code": "SWL01",
        "name": "Core Set",
        "released_at": "2018-03-22",
        "units": [
            {
                "title": "Darth Vader",
                "subtitle": "Dark Lord of the Sith",
                "miniatures": 1,
            },
            {"title": "Stormtroopers", "subtitle": None, "miniatures": 7},
            {"title": "Rebel Troopers", "subtitle": None, "miniatures": 7},
        ],
    },
    {
        "code": "SWL07",
        "name": "Snowtroopers Unit Expansion",
        "released_at": "2018-06-01",
        "units": [{"title": "Snowtroopers", "subtitle": None, "miniatures": 7}],
    },
]


def body(rows: list[dict]) -> bytes:
    return json.dumps(rows, indent=1).encode()


def captures() -> list[tuple[str, str, str, bytes, datetime]]:
    """Return every capture of the two days.

    The first day has the four files, and the second the changed one.
    """
    first = (
        ("units", UNITS),
        ("upgrades", UPGRADES),
        ("points", points(FIRST)),
        ("kits", KITS),
    )
    return [
        *(
            ("legion", feed, f"{BASE}/{feed}.json", body(rows), FIRST)
            for feed, rows in first
        ),
        ("legion", "points", f"{BASE}/points.json", body(points(SECOND)), SECOND),
    ]


if __name__ == "__main__":
    shutil.rmtree(STORE, ignore_errors=True)
    catalog.store(STORE, captures())
