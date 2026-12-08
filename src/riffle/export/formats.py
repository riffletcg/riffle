"""Decklists other apps import.

    moxfield   Commander / Deck sections, "1 Name (SET) 123" when pinned
    manabox    one card per line, "1 Name (SET) 123" when pinned
    arena      MTG Arena import: Commander / Deck / Sideboard, names only
    mtgo       .txt: main deck, blank line, sideboard — the commander goes
               in the sideboard, which is how MTGO reads Commander lists
    tcgplayer  mass entry for what's missing: only cards you still need

Pinning (pin="owned") writes the set and collector number of a printing you
actually own, so an import stops picking arbitrary printings. Cards you
don't own stay unpinned.
"""

from riffle.analysis.ownership import BUY, Row
from riffle.models import Deck, DeckEntry, Holding
from riffle.store import Catalog


def owned_printings(holdings: list[Holding]) -> dict[str, Holding]:
    """Return the owned printing to pin for each card id: most copies, then non-foil."""
    best: dict[str, Holding] = {}
    for h in holdings:
        if h.card_id and h.set_code and h.collector_number and h.source == "manabox":
            cur = best.get(h.card_id)
            if cur is None or (h.quantity, not h.foil) > (cur.quantity, not cur.foil):
                best[h.card_id] = h
    return best


def _line(e: DeckEntry, name: str, pins: dict[str, Holding]) -> str:
    h = pins.get(e.card_id or "")
    if h:
        return f"{e.quantity} {name} ({h.set_code}) {h.collector_number}"
    if e.set_code and e.collector_number:
        return f"{e.quantity} {name} ({e.set_code}) {e.collector_number}"
    return f"{e.quantity} {name}"


def _name(e: DeckEntry, catalog: Catalog | None) -> str:
    return catalog.name(e.card_id) if (catalog and e.card_id) else e.name


def moxfield(
    deck: Deck, catalog: Catalog | None = None, pins: dict[str, Holding] | None = None
) -> str:
    """Write a deck as Moxfield imports it: a section a board, with pinned printings."""
    pins = pins or {}
    out = []
    for board, header in (
        ("commander", "Commander"),
        ("companion", "Companion"),
        ("main", "Deck"),
        ("sideboard", "Sideboard"),
    ):
        cards = deck.board(board)
        if cards:
            out += [header] + [_line(e, _name(e, catalog), pins) for e in cards] + [""]
    return "\n".join(out).rstrip() + "\n"


def manabox(
    deck: Deck, catalog: Catalog | None = None, pins: dict[str, Holding] | None = None
) -> str:
    """Write a deck as ManaBox imports it: a card a line, pinned where a printing is."""
    pins = pins or {}
    ordered = (
        deck.board("commander")
        + deck.board("companion")
        + deck.board("main")
        + deck.board("sideboard")
    )
    return "\n".join(_line(e, _name(e, catalog), pins) for e in ordered) + "\n"


def mtgo(
    deck: Deck, catalog: Catalog | None = None, pins: dict[str, Holding] | None = None
) -> str:
    """Write a deck for Magic Online: the main deck, a blank line, and the sideboard."""

    def nm(e: DeckEntry) -> str:
        return (
            catalog.mtgo_name(e.card_id)
            if (catalog and e.card_id)
            else e.name.split(" // ")[0]
        )

    main = [f"{e.quantity} {nm(e)}" for e in deck.board("main")]
    side = [
        f"{e.quantity} {nm(e)}"
        for e in deck.board("commander")
        + deck.board("companion")
        + deck.board("sideboard")
    ]
    return "\n".join(main + (["", *side] if side else [])) + "\n"


def arena(
    deck: Deck, catalog: Catalog | None = None, pins: dict[str, Holding] | None = None
) -> str:
    """Write a deck as Arena imports it: Moxfield's sections, names alone."""
    return moxfield(deck, catalog, None)


def tcgplayer(rows: list[Row]) -> str:
    """Write the cards still to buy as a store's mass entry: a count and name a line."""
    return "\n".join(f"{r.shortfall} {r.name}" for r in rows if r.status == BUY) + "\n"


DECKLISTS = {"moxfield": moxfield, "manabox": manabox, "mtgo": mtgo, "arena": arena}
FORMATS = (*DECKLISTS, "tcgplayer")


def render(
    fmt: str,
    deck: Deck,
    rows: list[Row],
    catalog: Catalog | None,
    pins: dict[str, Holding] | None,
) -> str:
    """Write a deck in one of ``FORMATS``; ``tcgplayer`` lists only the rows to buy."""
    return (
        tcgplayer(rows) if fmt == "tcgplayer" else DECKLISTS[fmt](deck, catalog, pins)
    )
