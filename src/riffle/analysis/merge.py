"""Merge: the fewest decks that hold a group's lists, each within r swaps of its base.

A deck is a base, one of the lists, and a swap list for each of its other lists.
Choosing the fewest bases that leave every list within r swaps of one is a set cover,
solved exactly as an integer program by HiGHS (Huangfu and Hall 2018); among the fewest,
the bases whose swap lists are shortest in total win, which the same program settles by
weighing one base more than any total of swaps can be. Since swaps are a metric, two
things follow and are checked on every merge: no swap list is longer than r, and any two
lists of one deck are within 2r swaps of each other, never more.

Lists are grouped before they are merged: by commander, so a deck never changes its
commander, or by colour identity, so a deck may, each change of commander costing k
swaps. Unless r is given, each format's r is learned from its chance line: the largest r
for which 2r stays under the line, so any two lists merged into one deck are nearer than
unrelated lists come by chance.
"""

import math
from collections.abc import Sequence
from dataclasses import dataclass

import highspy

from riffle.analysis import charts, measures, running, statistics
from riffle.analysis.charts import Chart, Series
from riffle.analysis.measures import Held
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context, Parameter, Refused

type Matrix = Sequence[Sequence[int]]

RADIUS = Parameter(
    "r",
    int,
    None,
    "The most swaps from a list to its deck's base; learned from the chance line when "
    "not given",
)
COST = Parameter(
    "k",
    int,
    1,
    "The swaps a change of commander costs, when lists are grouped by colours",
)
GROUP = Parameter(
    "group",
    str,
    "commander",
    "How lists are grouped before they are merged: commander or colours",
)
GROUPS = ("commander", "colours")


@dataclass(frozen=True)
class Deck:
    """A merged deck: its base, its lists, and the most swaps between two of them."""

    base: int
    members: tuple[int, ...]
    widest: int


def _reach(
    swaps: Matrix, x: int, r: int, members: Sequence[int]
) -> list[tuple[int, int]]:
    """Return the lists within r swaps of a list, as (swaps, list), nearest first.

    Ties put the lower list first.
    """
    return sorted((swaps[x][y], y) for y in members if swaps[x][y] <= r)


def _components(swaps: Matrix, r: int) -> list[list[int]]:
    """Return the lists in parts no base can bridge, joining lists within r swaps."""
    parent = list(range(len(swaps)))

    def root(x: int) -> int:
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    for x in range(len(swaps)):
        for _d, y in _reach(swaps, x, r, range(len(swaps))):
            parent[root(x)] = root(y)
    found: dict[int, list[int]] = {}
    for x in range(len(swaps)):
        found.setdefault(root(x), []).append(x)
    return list(found.values())


def _solve(solver: highspy.Highs) -> None:
    """Solve to optimality, retrying without presolve, and raise on a second failure."""
    solver.run()
    if solver.getModelStatus() != highspy.HighsModelStatus.kOptimal:
        solver.setOptionValue("presolve", "off")
        solver.run()
    status = solver.getModelStatus()
    if status != highspy.HighsModelStatus.kOptimal:
        raise RuntimeError(
            f"the set cover was not solved: {solver.modelStatusToString(status)}"
        )


def _program(swaps: Matrix, r: int, members: list[int], assign: bool) -> list[int]:
    """Return one part's bases by integer program: the fewest, then the shortest swaps.

    Each list's base indicator is binary. With assign, each list also takes a share of
    each base in reach, its shares summing to one and none above its base's indicator,
    and a base costs one more than any total of swaps, so the fewest bases come first.
    """
    solver = highspy.Highs()  # type: ignore[no-untyped-call]
    solver.setOptionValue("output_flag", False)
    # Every objective is a whole number, so a gap under one proves the optimum.
    solver.setOptionValue("mip_rel_gap", 0.0)
    solver.setOptionValue("mip_abs_gap", 0.5)
    count = len(members)
    column = {x: n for n, x in enumerate(members)}
    base_cost = count * r + 1 if assign else 1
    solver.addVars(count, [0.0] * count, [1.0] * count)
    solver.changeColsCost(count, list(range(count)), [float(base_cost)] * count)
    for n in range(count):
        solver.changeColIntegrality(n, highspy.HighsVarType.kInteger)
    for x in members:
        reach = _reach(swaps, x, r, members)
        bases = [column[b] for _d, b in reach]
        if assign:
            first = solver.getNumCol()
            shares = list(range(first, first + len(bases)))
            solver.addVars(len(bases), [0.0] * len(bases), [1.0] * len(bases))
            solver.changeColsCost(len(shares), shares, [float(d) for d, _b in reach])
            solver.addRow(1.0, 1.0, len(shares), shares, [1.0] * len(shares))
            for share, b in zip(shares, bases, strict=True):
                solver.addRow(-highspy.kHighsInf, 0.0, 2, [share, b], [1.0, -1.0])
        else:
            solver.addRow(1.0, highspy.kHighsInf, len(bases), bases, [1.0] * len(bases))
    _solve(solver)
    chosen = solver.getSolution().col_value
    return [members[n] for n in range(count) if chosen[n] > 0.5]


def _bases(swaps: Matrix, r: int, members: list[int], assign: bool) -> list[int]:
    """Return one part's bases: one list that reaches all, or else the program's.

    Of the lists that reach all, the one nearest in total is chosen.
    """
    whole = [
        (sum(d for d, _y in reach), b)
        for b in members
        if len(reach := _reach(swaps, b, r, members)) == len(members)
    ]
    return [min(whole)[1]] if whole else _program(swaps, r, members, assign)


def fewest(swaps: Matrix, r: int) -> int:
    """Return the fewest bases that leave every list within r swaps of one."""
    return sum(
        len(_bases(swaps, r, part, assign=False)) for part in _components(swaps, r)
    )


def merge(swaps: Matrix, r: int) -> list[int]:
    """Return each list's base: the fewest bases, then the shortest swap lists.

    Each list goes to its nearest base.

    Args:
        swaps: The swaps between every two lists.
        r: The most swaps from a list to its base.
    """
    if r < 0:
        raise ValueError(f"r is a number of swaps, 0 or more, not {r}")
    found = list(range(len(swaps)))
    for part in _components(swaps, r):
        bases = set(_bases(swaps, r, part, assign=True))
        for x in part:
            found[x] = next(b for _d, b in _reach(swaps, x, r, part) if b in bases)
    check(swaps, found, r)
    return found


def decks(swaps: Matrix, bases: Sequence[int]) -> list[Deck]:
    """Gather lists into decks, each with the most swaps between two of its lists."""
    held: dict[int, list[int]] = {}
    for x, base in enumerate(bases):
        held.setdefault(base, []).append(x)
    return [
        Deck(base, tuple(members), max(swaps[x][y] for x in members for y in members))
        for base, members in held.items()
    ]


def check(swaps: Matrix, bases: Sequence[int], r: int) -> None:
    """Refuse a merge with a swap list over r, or two lists of a deck over 2r apart.

    Raises:
        RuntimeError: A guarantee is broken, which would be a fault here and never a
            merge to keep.
    """
    for deck in decks(swaps, bases):
        longest = max(swaps[x][deck.base] for x in deck.members)
        if longest > r or deck.widest > 2 * r:
            raise RuntimeError(
                f"a deck based on list {deck.base} has a swap list of {longest} and "
                f"two lists {deck.widest} swaps apart, past r = {r} and 2r = {2 * r}"
            )


def _group(held: Held, by: str) -> str:
    """Name the group a list is merged in: its commanders, or its colour identity."""
    if by == GROUPS[0]:
        return " and ".join(sorted(held.command)) or "no commander"
    if held.identity is None:
        return "no commander"
    return "".join(sorted(held.identity)) or "colourless"


def _radius(line: int | None) -> int:
    """Return the largest r whose 2r stays under a chance line, or 0 with no line."""
    return max(math.ceil(line / 2) - 1, 0) if line is not None else 0


def run(context: Context) -> Report:
    """Merge each format's lists, group by group, into the fewest decks."""
    given, cost, by = (context.parameters[each.name] for each in (RADIUS, COST, GROUP))
    if by not in GROUPS or cost < 1 or (given is not None and given < 0):
        raise Refused(
            f"merge groups by {' or '.join(GROUPS)}, with k at least 1 and r at least 0"
        )
    grouped = measures.populations([measures.hold(each) for each in context.lists()])
    learned = measures.chances(grouped, context) if given is None else {}
    populations, rows, variants, matrices = [], [], [], []
    for key, members in grouped.items():
        line = learned[key].line if key in learned else None
        r = given if given is not None else _radius(line)
        groups: dict[str, list[Held]] = {}
        for each in members:
            groups.setdefault(_group(each, by), []).append(each)
        kept = 0
        for name, lists in groups.items():
            swaps = measures.whole_swaps(lists, cost)
            matrices.append((swaps, r))
            for deck in decks(swaps, merge(swaps, r)):
                kept += 1
                base = lists[deck.base]
                rows.append(
                    (
                        key[1],
                        name,
                        base.name,
                        len(deck.members),
                        max(swaps[x][deck.base] for x in deck.members),
                        deck.widest,
                        r,
                    )
                )
                variants += [
                    (
                        key[1],
                        name,
                        base.name,
                        lists[x].name,
                        swaps[x][deck.base],
                        *measures.changes(
                            measures.whole(base), measures.whole(lists[x])
                        ),
                    )
                    for x in deck.members
                    if x != deck.base
                ]
        populations.append((key[1], len(members), line, r, kept))
    widest = max([2 * r for _swaps, r in matrices] + [1])
    curve = [
        (radius, sum(fewest(swaps, radius) for swaps, _r in matrices))
        for radius in range(widest + 1)
    ]
    return Report(
        "Merge",
        [
            f"{sum(row[1] for row in populations)} lists merged into {len(rows)} "
            f"decks, grouped by {by}"
            + (
                f", a change of commander costing {cost} swaps."
                if by == GROUPS[1]
                else "."
            ),
            "No swap list is longer than its format's r, and no two lists of a deck "
            "are more than 2r swaps apart; both were checked.",
        ],
        [
            Table(
                "decks",
                "One row a deck: its format and group, its base list, its lists, its "
                "longest swap list, the most swaps between two of its lists, and the r "
                "it was merged within.",
                (
                    "format",
                    "group",
                    "base",
                    "lists",
                    "longest swap list",
                    "widest pair",
                    "r",
                ),
                rows,
            ),
            Table(
                "variants",
                "One row a list merged into a deck other than its base: the swaps from "
                "the base, and the cards it takes out and puts in. A commander is "
                "written as 'commander: ' and its name.",
                ("format", "group", "base", "list", "swaps", "out", "in"),
                variants,
            ),
            Table(
                "populations",
                "One row a format: its lists, its chance line where r was learned, its "
                "r, and its decks.",
                ("format", "lists", "chance line", "r", "decks"),
                populations,
            ),
            Table(
                "curve",
                "One row a radius: the fewest decks that would hold every list within "
                "that many swaps of a base.",
                ("radius", "decks"),
                curve,
            ),
        ],
        [
            Chart(
                "curve",
                "Decks kept at each radius",
                "The fewest decks that hold every list within each radius, from 0 "
                f"swaps, where every distinct list is a deck of its own, to {widest}: "
                + "; ".join(
                    f"radius {radius}: {count} decks" for radius, count in curve
                )
                + ".",
                "Read across: each step right allows a list one more swap from its "
                "base, and the line falls as lists merge.",
                "A line shows how fast the decks fall as the radius grows, which tells "
                "where a larger r stops paying.",
                "Every radius is summed over every group, whatever r each format was "
                "merged within.",
                charts.line(
                    "Decks kept at each radius",
                    "The fewest decks at each radius.",
                    "radius (swaps)",
                    "decks",
                    [
                        Series(
                            "decks",
                            [(float(radius), float(count)) for radius, count in curve],
                        )
                    ],
                ),
                "curve",
            )
        ],
        [
            Decision(
                "r",
                str(given)
                if given is not None
                else "each format's largest r with 2r under its chance line",
                "the parameter"
                if given is not None
                else "the chance line, so two lists of one deck are nearer than chance",
                "A given r, or a different quantile for the chance line.",
            ),
            Decision(
                "Grouping",
                by,
                "by commander a deck keeps its commander; by colours a deck may change "
                "it",
                "A use that merges across commanders, or keeps them apart.",
            ),
            Decision(
                "k",
                str(cost),
                "the least cost that keeps whole-list swaps a metric in whole numbers: "
                "a commander counts as one card",
                "A use where a commander's change should weigh more than one card's.",
            ),
            Decision(
                "The tie between equal covers",
                "the bases with the shortest swap lists in total, then the lower list",
                "the shortest swap lists are the least to change between a deck's "
                "lists",
                "Nothing: the fewest decks come first.",
            ),
            *(measures.chance_decisions(context) if given is None else []),
        ],
        [
            Source(
                "Huangfu and Hall, 'Parallelizing the dual revised simplex method', "
                "Mathematical Programming Computation 10, 2018 (HiGHS)",
                "https://doi.org/10.1007/s12532-017-0130-5",
            ),
            *(measures.CHANCE_SOURCES if given is None else []),
        ],
        # The r each format was merged within, which the record holds in place of an r
        # not given.
        parameters={RADIUS.name: [row[3] for row in populations]},
        seed=context.seed,
        generator=statistics.GENERATOR,
    )


ANALYSIS = Analysis(
    "merge",
    "The fewest decks that hold every list within r swaps of its deck's base, each "
    "with its swap lists.",
    running.LISTS,
    run,
    (RADIUS, COST, GROUP, measures.QUANTILE, measures.DRAWS),
    seeded=True,
)
