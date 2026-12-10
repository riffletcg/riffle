"""Core and flex: the cards all of a deck's lists play, most play, and any one plays.

A deck is the lists of one game and format under one commander, or under none. Of a deck
of three lists or more, the cards every list plays are its fixed cards, the cards at
least half of its lists play are its core, and every card any list plays is its union;
what the union holds beyond the core is the flex. Each copy is counted on its own, so a
deck whose lists all play two Lightning Bolts and half of them four has two in every
list and four in its core.
"""

import math
from collections import Counter
from collections.abc import Sequence
from dataclasses import dataclass

from riffle.analysis import charts, measures, running
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.measures import Held, Zone
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context

FEWEST = 3
"""The fewest lists a deck has for its core to differ from its fixed cards."""


@dataclass(frozen=True)
class Core:
    """A deck's cards by how many of its lists play them, each card by its copies."""

    every: Zone
    core: Zone
    union: Zone


def core_and_flex(zones: Sequence[Zone]) -> Core:
    """Return the cards every list plays, half or more play, and any one plays."""
    held = Counter(element for zone in zones for element in measures.elements(zone))

    def played(lists: int) -> Zone:
        return Counter(
            name for (name, _copy), playing in held.items() if playing >= lists
        )

    return Core(played(len(zones)), played(math.ceil(len(zones) / 2)), played(1))


def decks(held: Sequence[Held]) -> dict[str, list[Held]]:
    """Group lists into decks, each named by its format and its commanders."""
    found: dict[str, list[Held]] = {}
    for population, members in measures.populations(held).items():
        for each in members:
            commanders = " and ".join(sorted(each.command)) or "no commander"
            found.setdefault(
                f"{population[1] or 'no format'}: {commanders}", []
            ).append(each)
    return found


def run(context: Context) -> Report:
    """Find each deck's fixed cards, its core, and its union."""
    grouped = decks([measures.hold(each) for each in context.lists()])
    summary, cards = [], []
    rows: list[tuple[str, int, int, int, int]] = []
    for deck, members in grouped.items():
        if len(members) >= FEWEST:
            found = core_and_flex([each.main for each in members])
            every, core, union = (
                sum(zone.values()) for zone in (found.every, found.core, found.union)
            )
            rows.append((deck, len(members), every, core, union))
            playing = Counter(name for each in members for name in each.main)
            cards += sorted(
                (
                    (
                        deck,
                        name,
                        found.every[name],
                        found.core[name],
                        count,
                        playing[name],
                    )
                    for name, count in found.union.items()
                ),
                key=lambda row: (-row[2], -row[3], -row[4], row[1]),
            )
        else:
            summary.append(
                f"{deck} has {len(members)} lists, fewer than {FEWEST}: "
                f"{', '.join(each.name for each in members)}."
            )
    counted = ("in every list", "in the core", "in any list")
    tables = [
        Table(
            "decks",
            "One row a deck of at least three lists: how many cards, counting each "
            "copy, its lists all play, at least half of them play, and any one plays. "
            "Basic lands are left out.",
            ("deck", "lists", *counted),
            rows,
        ),
        Table(
            "cards",
            "One row a card a deck plays: the copies of it in every list, in the core, "
            "and in any list, and how many of the deck's lists play it at all.",
            ("deck", "card", *counted, "lists playing it"),
            cards,
        ),
    ]
    shown = (
        [
            Chart(
                "core",
                "Cards in each deck's core",
                "For each deck of at least three lists, the number of cards, counting "
                "each copy, that at least half of its lists play: "
                f"{'; '.join(f'{row[0]}: {row[3]}' for row in rows)}.",
                "Each bar is one deck; its length is the size of its core.",
                "A bar a deck reads its one number at a glance, and decks sort in the "
                "order of the table.",
                "The core's size depends on how many lists a deck has: with more "
                "lists, a card must be in more of them. Basic lands are left out.",
                charts.bars(
                    "Cards in each deck's core",
                    "The size of each deck's core.",
                    "cards",
                    [Bar(row[0], row[3]) for row in rows],
                ),
                "decks",
            )
        ]
        if rows
        else []
    )
    return Report(
        "Core and flex",
        [
            f"{len(rows)} decks of at least {FEWEST} lists, read from "
            f"{sum(len(each) for each in grouped.values())} lists.",
            *summary,
        ],
        tables,
        shown,
        [
            Decision(
                "The core",
                "the cards at least half of a deck's lists play, rounding half up",
                "a majority, the usual line for what a group mostly does",
                "A deck where a stricter or looser share separates its cards better.",
            ),
            Decision(
                "The fewest lists",
                str(FEWEST),
                "with two lists, a card in half of them is a card in either, so the "
                "core is the union",
                "Nothing: under three lists the three counts cannot differ.",
            ),
            Decision(
                "A deck",
                "the lists of one game and format under the same commanders",
                "a commander fixes what a Commander deck can play, so lists under one "
                "are the same deck's",
                "Grouping by the merge's decks instead, once its decks are kept as "
                "lists.",
            ),
        ],
        [
            Source(
                "Magic: The Gathering Comprehensive Rules, 100.2a, basic lands in a "
                "deck",
                "https://magic.wizards.com/en/rules",
            )
        ],
    )


ANALYSIS = Analysis(
    "core-and-flex",
    "The cards every list of a deck plays, the cards at least half of them play, and "
    "every card any plays.",
    running.LISTS,
    run,
)
