"""Made-up files of the owner's on the two days: two collection exports and a deck list.

Between the exports one Bolt is sold, a Sol Ring is bought with its price, a foil Bolt
moves from one binder to another, and a card whose printing no catalog knows stays the
same. The deck list is written, then edited the next day.
"""

import csv
import io
from datetime import datetime

from tests.build.catalog import FIRST, SECOND, SOL_RING_ALPHA, uid

BOLT = uid("printing/bolt/tst")
UNKNOWN = uid("printing/no such printing")
HEADER = (
    "Binder Name",
    "Binder Type",
    "Name",
    "Set code",
    "Collector number",
    "Foil",
    "Quantity",
    "Scryfall ID",
    "Purchase price",
    "Purchase price currency",
    "Condition",
    "Language",
)
DECK = "decks/burn"


def export(day: datetime) -> bytes:
    """Write the collection as ManaBox exports it on one day."""
    first = day == FIRST
    rows = [
        (
            "Trade",
            "binder",
            "Lightning Bolt",
            "TST",
            "10",
            "normal",
            "4" if first else "3",
            BOLT,
            "",
            "",
            "near_mint",
            "en",
        ),
        (
            "Trade" if first else "Keep",
            "binder",
            "Lightning Bolt",
            "TST",
            "10",
            "foil",
            "1",
            BOLT,
            "",
            "",
            "near_mint",
            "en",
        ),
        (
            "Box",
            "list",
            "Mystery Card",
            "XXX",
            "1",
            "normal",
            "2",
            UNKNOWN,
            "",
            "",
            "near_mint",
            "en",
        ),
    ]
    if not first:
        rows.append(
            (
                "Keep",
                "binder",
                "Sol Ring",
                "LEA",
                "269",
                "normal",
                "1",
                SOL_RING_ALPHA,
                "2000.00",
                "USD",
                "excellent",
                "en",
            )
        )
    written = io.StringIO()
    writer = csv.writer(written)
    writer.writerow(HEADER)
    writer.writerows(rows)
    return ("\ufeff" + written.getvalue()).encode()


def deck(day: datetime) -> bytes:
    """Write the deck list as the owner keeps it on one day."""
    main = (
        "4 Lightning Bolt\n2 Sol Ring\n"
        if day == FIRST
        else "4 Lightning Bolt\n1 Sol Ring\n1 Fire // Ice\n"
    )
    return (main + "\nSideboard\n2 Fire // Ice\n").encode()


def captures() -> list[tuple[str, str, bytes, datetime]]:
    """Return every file of the two days.

    Give what made it, what it is, its bytes, and when it changed.
    """
    return [
        each
        for day in (FIRST, SECOND)
        for each in (
            ("manabox", "collection", export(day), day.replace(hour=12)),
            ("lists", DECK, deck(day), day.replace(hour=13)),
        )
    ]
