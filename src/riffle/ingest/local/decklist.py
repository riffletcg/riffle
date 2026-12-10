"""Plain-text decklists: Moxfield, Archidekt, MTGA, MTGO .txt.

Accepted line shapes:
    1 Sol Ring
    1x Sol Ring
    1 Sol Ring (M3C) 283
    1 Sol Ring (M3C) 283 *F*
Section headers switch the board: Commander, Deck, Mainboard, Sideboard,
Companion. Maybeboard / Considering / Tokens sections are skipped — those
cards aren't in the deck. Zero-quantity lines are skipped. Lines starting
with # or // are comments. A blank line after the main deck starts the
sideboard only in MTGO-style lists (no headers).
"""

import re

from riffle.models import Deck, DeckEntry

LINE = re.compile(
    r"^\s*(?P<qty>\d+)x?\s+(?P<name>.+?)"
    r"(?:\s+\((?P<set>[A-Za-z0-9]{2,6})\)(?:\s+(?P<num>[^\s*]+))?)?"
    r"(?:\s+\*[A-Z]+\*)*\s*$"
)

HEADERS = {
    "commander": "commander",
    "commanders": "commander",
    "deck": "main",
    "main": "main",
    "mainboard": "main",
    "maindeck": "main",
    "sideboard": "sideboard",
    "companion": "companion",
}
SKIPPED = {"maybeboard", "maybe", "considering", "tokens", "attractions", "stickers"}


def parse_text(text: str, slug: str = "deck") -> Deck:
    """Read a plain-text decklist (see above) as a deck named slug."""
    deck = Deck(slug=slug)
    # Files made on Windows can start with a byte-order mark.
    text = text.lstrip("\ufeff")
    board: str | None = "main"
    saw_header = False
    saw_main = False
    for raw in text.splitlines():
        line = raw.strip()
        key = line.rstrip(":").lower()
        if not line:
            # A blank line after the main deck starts the sideboard: the MTGO .txt
            # convention.
            if saw_main and not saw_header:
                board = "sideboard"
        elif key in HEADERS or key in SKIPPED:
            # A skipped section's board is None.
            board, saw_header = HEADERS.get(key), True
        elif not line.startswith(("#", "//")) and board is not None:
            m = LINE.match(line)
            if m and int(m["qty"]) > 0:
                deck.entries.append(
                    DeckEntry(
                        name=m["name"].strip(),
                        quantity=int(m["qty"]),
                        board=board,
                        set_code=m["set"].upper() if m["set"] else None,
                        collector_number=m["num"],
                    )
                )
                saw_main = saw_main or board == "main"
    return deck
