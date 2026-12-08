"""Metagame: what a format's published lists play, by card and by archetype.

A card's share of a format is the share of the format's lists that play it, in any
section, with its 95 % Wilson interval and the number of lists it is read from. The
cards are ranked by the lower bound of the interval, so a card seen in few lists cannot
lead on luck; a share read from fewer lists than the ``few`` parameter is marked as too
few and still shown. An archetype's share is the share of the format's lists the
metagame dataset names it for, a list it could not name counted under the name it gives
such a list.

The lists read are the public ones of the metagame dataset, unless other lists are
named.
"""

import dataclasses
from collections import Counter, defaultdict
from collections.abc import Iterable, Mapping
from typing import Any

from riffle.analysis import charts, running, statistics
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import OWNED, PUBLISHED, Analysis, Context, Parameter
from riffle.analysis.statistics import Estimate
from riffle.lists import Kept

UNIT = "lists"
NO_FORMAT = "no format"
DRAWN = 15
"""The most cards a format's chart draws; its table holds every one."""


def _formats(kept: Iterable[Kept]) -> dict[str, list[Kept]]:
    found: dict[str, list[Kept]] = defaultdict(list)
    for each in kept:
        found[each.format or NO_FORMAT].append(each)
    return dict(sorted(found.items()))


def _ranked[K](playing: Counter[K], n: int) -> dict[K, Estimate]:
    shares = {key: statistics.wilson(count, n, UNIT) for key, count in playing.items()}
    return {key: shares[key] for key in statistics.rank(shares)}


def cards(kept: Iterable[Kept]) -> dict[str, dict[str, Estimate]]:
    """Return each card's share of each format's lists, by format and card name.

    Cards are ranked by lower bound.
    """
    found = {}
    for format, members in _formats(kept).items():
        names: dict[str, str] = {}
        for each in members:
            for line in each.lines:
                names.setdefault(line.item_id or line.name, line.name)
        playing = Counter(
            names[key]
            for each in members
            for key in {line.item_id or line.name for line in each.lines}
        )
        found[format] = _ranked(playing, len(members))
    return found


def archetypes(
    kept: Iterable[Kept], named: Mapping[str, str]
) -> dict[str, dict[str, Estimate]]:
    """Return each archetype's share of each format's lists, by format and archetype.

    Archetypes are ranked by lower bound.

    Args:
        kept: The lists.
        named: Each list's archetype, by list; a list with none is left out of its
            format's count.
    """
    found = {}
    for format, members in _formats(kept).items():
        known = [each for each in members if each.list_id in named]
        if known:
            found[format] = _ranked(
                Counter(named[each.list_id] for each in known), len(known)
            )
    return found


def _rows(
    found: Mapping[str, Mapping[str, Estimate]], few: int
) -> list[tuple[Any, ...]]:
    return [
        (
            format,
            key,
            round((share.value or 0) * share.n),
            share.n,
            share.value,
            share.interval_low,
            share.interval_high,
            share.method,
            share.method_version,
            share.few(few),
        )
        for format, each in found.items()
        for key, share in each.items()
    ]


def _chart(
    name: str, title: str, what: str, found: Mapping[str, Estimate], few: int
) -> Chart:
    shown = list(found.items())[:DRAWN]
    bars = [
        Bar(
            key,
            share.value or 0.0,
            (share.interval_low or 0.0, share.interval_high or 0.0),
        )
        for key, share in shown
    ]
    alt = (
        f"{title}, each with its 95 % interval: "
        + "; ".join(
            f"{bar.label} {bar.value:.2f} ({share.interval_low:.2f} to "
            f"{share.interval_high:.2f}, {share.n} lists)"
            for bar, (_key, share) in zip(bars, shown, strict=True)
        )
        + "."
    )
    return Chart(
        name,
        title,
        alt,
        f"Each bar is one {what}, ranked from the top by the lower end of its "
        "interval; its length is its share of the format's lists, and the whisker "
        "across it is the 95 % Wilson interval.",
        "Shares with intervals read best as bars with whiskers, ranked so that a short "
        "interval's lead is seen.",
        f"At most {DRAWN} are drawn, and the table holds every one; a share read from "
        f"fewer than {few} lists is marked too few in the table.",
        charts.bars(title, alt, "share of lists", bars),
        name.split("-")[0],
    )


def run(context: Context) -> Report:
    """Share every card and archetype of each format's lists."""
    reading_from = (
        dataclasses.replace(context, source=PUBLISHED)
        if context.source == OWNED
        else context
    )
    few = context.parameters["few"]
    kept = reading_from.lists()
    named = {
        row["list_id"]: row["archetype"]
        for row in context.rows("metagame", "archetypes")
    }
    by_card, by_archetype = cards(kept), archetypes(kept, named)
    estimate_columns = ("share", *statistics.COLUMNS, "too few")
    shown = [
        _chart(f"cards-{format}", f"Cards played most in {format}", "card", each, few)
        for format, each in by_card.items()
        if each
    ] + [
        _chart(
            f"archetypes-{format}", f"Archetypes of {format}", "archetype", each, few
        )
        for format, each in by_archetype.items()
        if each
    ]
    return Report(
        "Metagame",
        [
            f"Lists read: {len(kept)} {reading_from.source}, in {len(by_card)} "
            "formats; each card's and each archetype's share of a format's lists, with "
            "its 95 % Wilson interval, ranked by the interval's lower end."
        ],
        [
            Table(
                "cards",
                "One row a card of a format: the lists that play it in any section, "
                "the format's lists (n), its share with its interval, and whether n is "
                f"under {few}.",
                ("format", "card", "playing", "n", *estimate_columns),
                _rows(by_card, few),
                estimates=True,
            ),
            Table(
                "archetypes",
                "One row an archetype of a format: the lists named for it, the "
                "format's lists that have an archetype (n), its share with its "
                f"interval, and whether n is under {few}.",
                ("format", "archetype", "lists", "n", *estimate_columns),
                _rows(by_archetype, few),
                estimates=True,
            ),
        ],
        shown,
        [
            Decision(
                "The interval",
                "95 % Wilson score",
                "it keeps its coverage for few lists and for shares near 0 or 1, where "
                "the textbook one does not",
                "Nothing short of a better interval for a binomial share.",
            ),
            Decision(
                "The ranking",
                "by the interval's lower end",
                "a card seen in a few lists cannot lead on luck",
                "A question about the likeliest share, not the surest.",
            ),
            Decision(
                "Too few",
                f"fewer than {few} lists, the few parameter",
                "a share from so few lists moves a lot with one more list; it is "
                "marked and still shown",
                "The few parameter.",
            ),
            Decision(
                "The lists",
                "the metagame dataset's public lists, unless lists are named",
                "a metagame is what the public plays",
                "Naming lists, or a folder of them.",
            ),
        ],
        [
            Source(
                "Wilson, E. B. (1927). Probable inference, the law of succession, and "
                "statistical inference. Journal of the American Statistical "
                "Association 22(158), 209–212",
                "https://doi.org/10.1080/01621459.1927.10502953",
            ),
            Source(
                "Brown, L. D., Cai, T. T., and DasGupta, A. (2001). Interval "
                "estimation for a binomial proportion. Statistical Science 16(2), "
                "101–133",
                "https://doi.org/10.1214/ss/1009213286",
            ),
        ],
    )


ANALYSIS = Analysis(
    "metagame",
    "Each card's and each archetype's share of a format's published lists, with its "
    "Wilson interval, ranked by its lower bound.",
    running.LISTS,
    run,
    (
        Parameter(
            "few",
            int,
            30,
            "The fewest lists a share is read from before it is marked as too few.",
        ),
    ),
)
