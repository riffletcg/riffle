"""Ownership: each list's cards against the collection: owned, partly owned, or missing.

A card is owned when the collection holds at least as many copies as the list plays, in
any printing; partly owned when it holds some but fewer; missing when it holds none. A
line that matched no card is reported as no card, never dropped. A plain basic land is
always owned, since one is had at any table for nothing; a snow-covered basic is a card
like any other.

A lot of the collection counts toward a card through its printing alone. A lot whose
printing the catalog does not know is counted apart and never matched to a card by the
name its export gave, since a name cannot say which printing, or even which card, was
meant. Where a line names a printing, the copies held of that printing are shown beside
the rest.

A list of a format played on Magic: The Gathering Arena is also counted in wildcards:
the collection holds paper, so every copy is still to get there, at most four of a card,
each by the cheapest rarity the card has on Arena.
"""

from collections import Counter, defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import riffle.collection as collection
import riffle.lists as lists
from riffle.analysis import mana, running
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context
from riffle.collection import Holding
from riffle.lists import Kept

OWNED, PARTLY, MISSING, NO_CARD = "owned", "partly owned", "missing", "no card"
STATUSES = (OWNED, PARTLY, MISSING, NO_CARD)
ARENA = "arena"
PLAYSET = 4
"""The most copies of a card an Arena list needs wildcards for: four make a full set."""
RARITIES = ("common", "uncommon", "rare", "mythic")
NOT_ON_ARENA = "not on Arena"


@dataclass(frozen=True)
class Need:
    """A list's card: copies it plays, copies held, and those of the printing it names.

    Attributes:
        name: The card's name, or the line's own words when it matched no card.
        item_id: The card; None when the line matched none.
        needed: The copies the list plays, over every section.
        held: The copies the collection holds, in any printing.
        pinned: The copies held of the printing the list names; None when it names none.
        basic: Whether it is a plain basic land, always owned.
    """

    name: str
    item_id: str | None
    needed: int
    held: int
    pinned: int | None = None
    basic: bool = False

    @property
    def status(self) -> str:
        """Return whether the card is owned, partly owned, missing, or not a card."""
        if self.item_id is None:
            return NO_CARD
        if self.basic or self.held >= self.needed:
            return OWNED
        return PARTLY if self.held else MISSING

    @property
    def short(self) -> int:
        """Return the copies still to get."""
        return 0 if self.status == OWNED else self.needed - self.held


def held(
    holdings: Iterable[Holding], items: Mapping[str, str]
) -> tuple[dict[str, Counter[str]], list[Holding]]:
    """Return the copies held of each card, by printing.

    Also return the lots that no known printing ties to a card.

    Args:
        holdings: The collection's lots.
        items: Each printing's card, by printing.
    """
    copies: dict[str, Counter[str]] = defaultdict(Counter)
    loose = []
    for each in holdings:
        item_id = items.get(each.product_id or "")
        if item_id and each.product_id:
            copies[item_id][each.product_id] += each.qty
        else:
            loose.append(each)
    return dict(copies), loose


def needs(kept: Kept, copies: Mapping[str, Counter[str]]) -> list[Need]:
    """Return each card of a list once, against the copies held.

    Cards come in the order the list first names them.
    """
    lines: dict[tuple[str | None, str | None], list[lists.Line]] = {}
    for line in kept.lines:
        lines.setdefault(
            (line.item_id, None if line.item_id else line.name), []
        ).append(line)
    found = []
    for (item_id, _name), each in lines.items():
        needed = sum(line.count for line in each)
        if item_id is None:
            found.append(Need(each[0].name, None, needed, 0))
        else:
            printings = copies.get(item_id, Counter())
            pin = next((line.product_id for line in each if line.product_id), None)
            found.append(
                Need(
                    each[0].name,
                    item_id,
                    needed,
                    sum(printings.values()),
                    printings[pin] if pin else None,
                    mana.plain_basic(each[0].card),
                )
            )
    return found


def on_arena(kept: Kept) -> bool:
    """Say whether a list's format is played on Arena first, as its check is."""
    if not kept.format:
        return False
    try:
        return lists.definition(kept.game, kept.format).markets[:1] == (ARENA,)
    except lists.UnknownFormat:
        return False


def rarities(
    printings: Iterable[Mapping[str, Any]], products: Iterable[Mapping[str, Any]]
) -> dict[str, str]:
    """Return each card's cheapest rarity among its printings on Arena, by card."""
    there = {row["product_id"] for row in products if ARENA in (row["markets"] or ())}
    found: dict[str, str] = {}
    for row in printings:
        if row["product_id"] in there and row["rarity"] in RARITIES:
            best = found.get(row["item_id"])
            if best is None or RARITIES.index(row["rarity"]) < RARITIES.index(best):
                found[row["item_id"]] = row["rarity"]
    return found


def wildcards(needed: Sequence[Need], rarity: Mapping[str, str]) -> Counter[str]:
    """Return the wildcards a list needs on Arena, by rarity.

    A card not on Arena is counted apart.
    """
    found: Counter[str] = Counter()
    for need in needed:
        if need.item_id and not need.basic:
            found[rarity.get(need.item_id, NOT_ON_ARENA)] += min(need.needed, PLAYSET)
    return found


def collected(
    context: Context, kept: Sequence[Kept]
) -> tuple[dict[str, Counter[str]], list[Holding]]:
    """Return the collection's copies of each card the lists' games know.

    Also return the lots tied to no card.
    """
    items = {
        each.product_id: each.item_id
        for game in sorted({one.game for one in kept})
        for each in context.release(game).products
    }
    return held(collection.holdings(context.build_id, root=context.root), items)


def run(context: Context) -> Report:
    """Hold each list against the collection, and count an Arena list's wildcards."""
    kept = context.lists()
    copies, loose = collected(context, kept)
    arena = [each for each in kept if on_arena(each)]
    rarity = (
        rarities(
            context.rows("catalog", "printings"), context.rows("catalog", "products")
        )
        if arena
        else {}
    )
    per_list = [(each, needs(each, copies)) for each in kept]
    tables = [
        Table(
            "lists",
            "One row a list: how many of its cards are owned, partly owned, missing, "
            "and no card, and the copies still to get.",
            ("list", "game", "format", *STATUSES, "copies to get"),
            [
                (
                    each.name,
                    each.game,
                    each.format,
                    *(
                        sum(need.status == status for need in found)
                        for status in STATUSES
                    ),
                    sum(need.short for need in found),
                )
                for each, found in per_list
            ],
        ),
        Table(
            "cards",
            "One row a card of a list: the copies the list plays, the copies held in "
            "any printing, those held of the printing the list names where it names "
            "one, its status, and the copies to get.",
            (
                "list",
                "card",
                "needed",
                "held",
                "held of its printing",
                "status",
                "to get",
            ),
            [
                (
                    each.name,
                    need.name,
                    need.needed,
                    need.held,
                    need.pinned,
                    need.status,
                    need.short,
                )
                for each, found in per_list
                for need in found
            ],
        ),
    ]
    if arena:
        counted = {
            each.list_id: wildcards(found, rarity)
            for each, found in per_list
            if on_arena(each)
        }
        tables.append(
            Table(
                "wildcards",
                "One row a list of a format played on Arena: the wildcards it needs by "
                "rarity, at most four copies of a card, each at its cheapest rarity "
                "there; a card not on Arena is counted apart.",
                ("list", *RARITIES, NOT_ON_ARENA),
                [
                    (
                        each.name,
                        *(
                            counted[each.list_id][name]
                            for name in (*RARITIES, NOT_ON_ARENA)
                        ),
                    )
                    for each in arena
                ],
            )
        )
    return Report(
        "Ownership",
        [
            f"Lists held against the collection: {len(kept)}. Lots with no printing "
            f"the catalog knows: {len(loose)}, holding "
            f"{sum(each.qty for each in loose)} copies; they count toward no card."
        ],
        tables,
        (),
        [
            Decision(
                "Owned",
                "held in any printing, at least as many copies as the list plays",
                "a printing does not change what a card does in play",
                "A list kept for a printing, such as a cube of one set.",
            ),
            Decision(
                "A plain basic land",
                "always owned; a snow-covered basic is not",
                "plain basics are free at any table and in every game client; "
                "snow-covered ones are cards",
                "A table without spare basic lands.",
            ),
            Decision(
                "A lot with no known printing",
                "counted toward no card",
                "a name alone cannot say which printing, or which card, an export "
                "meant",
                "The catalog learning the printing, which ties the lot to its card.",
            ),
            Decision(
                "An Arena list",
                "a list whose format is played on Arena first; every copy needs a "
                "wildcard, at most four a card",
                "the collection holds paper, and four copies of a card are a full set "
                "on Arena",
                "An Arena collection kept beside the paper one.",
            ),
        ],
        [
            Source(
                "The owner's collection, as the private dataset's ledger holds it",
                "riffle.collection.holdings",
            ),
            Source(
                "Magic: The Gathering Arena, wildcards and card collection",
                "https://magic.wizards.com/en/mtgarena",
            ),
        ],
    )


ANALYSIS = Analysis(
    "ownership",
    "Each list against the collection: every card owned, partly owned, or missing, the "
    "copies to get, and an Arena list's wildcards by rarity.",
    running.LISTS,
    run,
)
