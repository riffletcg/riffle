"""Similarity: the lists most like each chosen list.

Each chosen list is compared with every other list of the source in its format, and a
list with a commander only with lists of its commanders' colour identity, since no other
could be a version of it. The nearest come first: by swaps between their main decks,
then by the larger Jaccard index, then by name. A list without a format is compared with
every list; one whose commander the release lacks, with every list of its format.
"""

from collections.abc import Sequence
from dataclasses import replace
from typing import Any

from riffle.analysis import charts, measures, running
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.measures import Held
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context, Parameter, Refused

LIMIT = Parameter(
    "limit", int, 10, "How many of the nearest lists to show for each chosen list"
)


def _comparable(target: Held, other: Held) -> bool:
    """Say whether a list is one the target is compared with."""
    return (
        other.kept.list_id != target.kept.list_id
        and other.kept.game == target.kept.game
        and (target.kept.format is None or other.kept.format == target.kept.format)
        and (target.identity is None or other.identity == target.identity)
    )


def nearest(target: Held, others: Sequence[Held], limit: int) -> list[tuple[Any, ...]]:
    """Return the lists most like the target as rows.

    Each row gives the list, the other, swaps, Jaccard index, and sideboard swaps.
    """
    found = []
    for other in others:
        if _comparable(target, other):
            alike = measures.jaccard(target.main, other.main)
            sideboards = (
                measures.swaps(target.sideboard, other.sideboard)
                if target.sideboard or other.sideboard
                else None
            )
            found.append(
                (
                    target.name,
                    other.name,
                    measures.swaps(target.main, other.main),
                    alike,
                    sideboards,
                )
            )
    return sorted(found, key=lambda row: (row[2], -(row[3] or 0.0), row[1]))[:limit]


def run(context: Context) -> Report:
    """Find the lists most like each chosen list."""
    limit = context.parameters[LIMIT.name]
    if limit < 1:
        raise Refused(f"the limit is at least 1, not {limit}")
    others = [measures.hold(each) for each in replace(context, names=()).lists()]
    chosen = {each.list_id for each in context.lists()}
    rows, alone = [], []
    for target in others:
        if target.kept.list_id in chosen:
            found = nearest(target, others, limit)
            rows += found
            alone += [] if found else [target.name]
    bars = [
        Bar(f"{row[0]} to {row[1]}", row[2])
        for n, row in enumerate(rows)
        if n == 0 or rows[n - 1][0] != row[0]
    ]
    return Report(
        "Similarity",
        [
            f"The {limit} nearest lists to each of {len(chosen)} lists, by swaps "
            "between main decks, basic lands aside.",
            *(f"{name} has no other list in its format and colours." for name in alone),
        ],
        [
            Table(
                "nearest",
                "One row a chosen list and one of its nearest: the swaps between their "
                "main decks, the share of their cards in common, counting each copy, "
                "and the swaps between their sideboards, empty when neither has one. "
                "Basic lands are left out.",
                ("list", "other", "swaps", "Jaccard", "sideboard swaps"),
                rows,
            )
        ],
        [
            Chart(
                "nearest",
                "Each list's nearest",
                "For each chosen list, the swaps to the list most like it: "
                + "; ".join(f"{bar.label}: {bar.value:g}" for bar in bars)
                + ".",
                "Each bar is a chosen list and its nearest; a shorter bar is a nearer "
                "list, and no bar is a copy.",
                "One number a list reads best as a bar.",
                "Swaps count cards, not what the cards do: two lists a few swaps apart "
                "can still play differently.",
                charts.bars(
                    "Each list's nearest", "Swaps to the nearest list.", "swaps", bars
                ),
                "nearest",
            )
        ]
        if bars
        else [],
        [
            Decision(
                "The order",
                "swaps, then the larger Jaccard index, then name",
                "swaps are the work of turning one list into the other; the Jaccard "
                "index breaks a tie by size",
                "A use that weighs rare cards more, which the distance analysis's "
                "rarity-weighted distance does.",
            ),
            Decision(
                "Who is compared",
                "lists of the same game and format, and of the same colour identity "
                "under a commander",
                "a list of another format or colour cannot be a version of the chosen "
                "one",
                "Nothing within one format.",
            ),
            Decision(
                "Basic lands",
                "left out of every count",
                "any list may play as many as its colours need (Comprehensive Rules "
                "100.2a)",
                "A format that limits basic lands.",
            ),
        ],
        [
            Source(
                "Jaccard, 'The distribution of the flora in the alpine zone', New "
                "Phytologist 11(2), 1912",
                "https://doi.org/10.1111/j.1469-8137.1912.tb05611.x",
            ),
            Source(
                "Magic: The Gathering Comprehensive Rules, 100.2a",
                "https://magic.wizards.com/en/rules",
            ),
        ],
    )


ANALYSIS = Analysis(
    "similarity",
    "The lists most like each chosen list, by swaps, then the Jaccard index, then "
    "name.",
    running.LISTS,
    run,
    (LIMIT,),
)
