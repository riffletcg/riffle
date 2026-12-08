"""The measures of a list that every list analysis shares.

A list is compared zone by zone. A zone is counted by its cards' names as the catalog
gives them, so a two-faced card is one card whichever face its line names, and with its
basic lands left out, since any list may play as many of those as its colours need
(Comprehensive Rules 100.2a). The command zone is a zone of its own.

Two zones are as far apart as the swaps that turn one into the other, a swap being one
card out and one in; their Jaccard index is the share of their cards they hold in
common. Both read a zone as a multiset: the second copy of a card is an element of its
own. The rarity-weighted distance weighs each element by how few of the population's
lists hold it (Spärck Jones 1972) before taking the weighted Jaccard distance, so two
lists that share a rare card are nearer than two that share a staple. Swaps, the Jaccard
distance, and the weighted distance are each a metric: zero only for equal zones,
symmetric, and never longer than a way round through a third list.

A list's shape is the share of its spells at each mana value and the share of its cards
of each card type; two shapes are as far apart as the straight line between them. The
swaps and the shape are the core's, so every device measures a list the same way.

How alike two lists are by chance is learned from the lists themselves. Curveball trades
(Strona et al. 2014) shuffle a population's lists into lists no one built, each list
keeping its size and each card the number of lists that play it, and the chance line is
the number of swaps that a stated share of the shuffled pairs come within.
"""

import math
import random
from collections import Counter
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

import riffle_core

from riffle.analysis import mana, running, statistics
from riffle.analysis.report import Decision, Source
from riffle.lists import Kept, Line, describe

MAIN, SIDEBOARD, COMMAND = "main", "sideboard", "commander"
_NOTHING = riffle_core.list_shape([])
TYPES = tuple(each.card_type for each in _NOTHING.types)
TOP = len(_NOTHING.curve) - 1
"""The mana value whose bucket holds it and every higher one."""
SHAPE = (*(f"mana value {n}" for n in range(TOP)), f"mana value {TOP}+", *TYPES)
"""The names of a shape's parts, in order."""
BURN_IN = 10
"""The rounds of trades shuffled before the first draw; a round is one trade a list."""

type Zone = Counter[str]
type Element = tuple[str, int]


def counts(kept: Kept, zone: str = MAIN) -> Zone:
    """Count one zone of a list by card name, basic lands left out."""
    found: Zone = Counter()
    for line in kept.lines:
        if line.top == zone and not mana.is_basic(line.card, line.name):
            found[line.name] += line.count
    return found


def swap_table(zones: Sequence[Zone]) -> list[list[int]]:
    """Return the fewest swaps that turn each zone into each other one, by their places.

    Raises:
        ValueError: The zones hold more cards than the core counts.
    """
    found = riffle_core.list_swaps([riffle_core.Zone(dict(zone)) for zone in zones])
    _refuse(found.problems)
    return found.swaps


def swaps(a: Zone, b: Zone) -> int:
    """Return the fewest swaps that turn one zone into the other.

    That is the larger of the two sides' own cards.
    """
    return swap_table([a, b])[0][1]


def jaccard(a: Zone, b: Zone) -> float | None:
    """Return the share of two zones' cards that both hold; None if either is empty."""
    if a and b:
        return sum((a & b).values()) / sum((a | b).values())
    return None


def elements(zone: Zone) -> frozenset[Element]:
    """Return a zone's elements: each card's copies, as the first, second, and so on."""
    return frozenset(
        (name, copy) for name, held in zone.items() for copy in range(1, held + 1)
    )


@dataclass(frozen=True)
class Rarity:
    """Each element's weight in a population: how few of its lists hold it."""

    weights: dict[Element, float]
    rarest: float
    """The weight of an element no list of the population holds.

    It is as rare as one held once."""

    def weight(self, element: Element) -> float:
        """Return an element's weight."""
        return self.weights.get(element, self.rarest)


def rarity(population: Sequence[Zone]) -> Rarity:
    """Weigh each element by how few of the population's lists hold it.

    The weight is the logarithm of one more than the lists over the lists that hold it.

    The one added keeps a card that every list plays at a weight above zero, so it still
    counts toward how alike two lists are, only less than a rare one.
    """
    held = Counter(element for zone in population for element in elements(zone))
    total = len(population)
    return Rarity(
        {element: math.log(1 + total / lists) for element, lists in held.items()},
        math.log(1 + total),
    )


def rarity_distance(a: Zone, b: Zone, weights: Rarity) -> float:
    """Return the weighted Jaccard distance of two zones.

    It is one less the weight shared over the weight held.
    """
    ours, theirs = elements(a), elements(b)
    held = sum(weights.weight(each) for each in ours | theirs)
    if held:
        return 1 - sum(weights.weight(each) for each in ours & theirs) / held
    return 0.0


@dataclass(frozen=True)
class Held:
    """A list with its zones counted, read once for every measure."""

    kept: Kept
    main: Zone
    sideboard: Zone
    command: Zone
    identity: frozenset[str] | None
    """Its commanders' colour identity.

    It is None for a list without a commander, or with one the release lacks."""

    @property
    def name(self) -> str:
        """Return the list's name."""
        return self.kept.name

    @property
    def population(self) -> tuple[str, str]:
        """Return the lists it is compared with: its game's, in its format."""
        return self.kept.game, self.kept.format or ""


def hold(kept: Kept) -> Held:
    """Count a list's zones and read its commanders' colour identity."""
    commanders = [line.card for line in kept.lines if line.top == COMMAND]
    identity = (
        frozenset(
            colour
            for card in commanders
            if card
            for colour in card.fields.get("color_identity") or ()
        )
        if commanders and all(commanders)
        else None
    )
    return Held(
        kept, counts(kept), counts(kept, SIDEBOARD), counts(kept, COMMAND), identity
    )


def populations(held: Sequence[Held]) -> dict[tuple[str, str], list[Held]]:
    """Group lists by game and format, each group by name."""
    found: dict[tuple[str, str], list[Held]] = {}
    for each in sorted(held, key=lambda one: (one.name, one.kept.list_id)):
        found.setdefault(each.population, []).append(each)
    return dict(sorted(found.items()))


def whole(held: Held) -> Zone:
    """Count a list's main deck and command zone as one, a commander named as one."""
    return held.main + Counter(
        {f"{COMMAND}: {name}": count for name, count in held.command.items()}
    )


def whole_swaps(held: Sequence[Held], cost: int) -> list[list[int]]:
    """Return the swaps between every two lists' main decks.

    A change of commander costs ``cost`` swaps.
    """
    mains = swap_table([each.main for each in held])
    commands = swap_table([each.command for each in held])
    return [
        [
            main + cost * command
            for main, command in zip(by_main, by_command, strict=True)
        ]
        for by_main, by_command in zip(mains, commands, strict=True)
    ]


def changes(base: Zone, variant: Zone) -> tuple[str, str]:
    """Return the cards a variant takes out of its base and the cards it puts in.

    Each is written as count and name.
    """

    def written(zone: Zone) -> str:
        return "; ".join(f"{count} {name}" for name, count in sorted(zone.items()))

    return written(base - variant), written(variant - base)


def _card(line: Line) -> riffle_core.ShapeCard:
    """Return a main deck line as the core's shape reads it."""
    fields = line.card.fields if line.card else {}
    known = fields.get("type")
    return riffle_core.ShapeCard(
        line.count,
        str(known) if known else None,
        float(fields.get("mana_value") or 0),
        mana.is_basic(line.card, line.name),
    )


def shape(kept: Kept) -> tuple[float, ...]:
    """Return a main deck's shape.

    The shape is the share of its spells at each mana value, then of its cards of each
    type.

    A basic land is a land whether or not the release knows it; any other card the
    release lacks is left out, since its types and mana value are unknown. A card of two
    types counts toward each.
    """
    shaped = riffle_core.list_shape(
        [_card(line) for line in kept.lines if line.top == MAIN]
    )
    return (*shaped.curve, *(each.share for each in shaped.types))


def shape_distance(a: Sequence[float], b: Sequence[float]) -> float:
    """Return how far apart two shapes are: the straight line between them.

    Raises:
        ValueError: The shapes have different numbers of parts.
    """
    found = riffle_core.shape_distance(list(a), list(b))
    _refuse(found.problems)
    return found.distance or 0.0


def _refuse(problems: Sequence[riffle_core.Problem]) -> None:
    """Raise the core's words for what is wrong, when anything is.

    Raises:
        ValueError: The core gave a problem.
    """
    if problems:
        raise ValueError("; ".join(describe(problems)))


@dataclass(frozen=True)
class Chance:
    """How alike a population's lists are by chance.

    Attributes:
        line: The swaps that the stated share of shuffled pairs come within; None for
            fewer than two lists.
        p: Each pair's p-value, by the indices of its lists: the share of draws in which
            the shuffled pair came as near as the pair itself, counting the pair as one
            draw.
        draws: The shuffled tables drawn.
        quantile: The share of shuffled pairs the line holds.
    """

    line: int | None
    p: dict[tuple[int, int], float]
    draws: int
    quantile: float


def _row_swaps(rows: Sequence[set[int]]) -> list[list[int]]:
    """Return the swaps between every two rows of elements, each element one card."""
    return swap_table([Counter(dict.fromkeys(map(str, row), 1)) for row in rows])


def curveball(rows: list[set[int]], rng: random.Random, trades: int) -> None:
    """Shuffle a table of lists in place; each keeps its size, each element its lists.

    Each trade takes two lists, pools the elements only one of them holds, and deals the
    pool back at random, each list taking as many as it gave.
    """
    for _v in range(trades if len(rows) > 1 else 0):
        i, j = rng.sample(range(len(rows)), 2)
        ours, theirs = rows[i] - rows[j], rows[j] - rows[i]
        if ours and theirs:
            pool = sorted(ours | theirs)
            rng.shuffle(pool)
            shared = rows[i] & rows[j]
            rows[i] = shared | set(pool[: len(ours)])
            rows[j] = shared | set(pool[len(ours) :])


def chance(
    zones: Sequence[Zone], rng: random.Random, draws: int, quantile: float
) -> Chance:
    """Learn how alike a population's lists are by chance, by shuffling their table.

    Args:
        zones: The population's lists, each one zone.
        rng: The generator the shuffles draw from.
        draws: How many shuffled tables to draw.
        quantile: The share of shuffled pairs the chance line holds, above 0 and
            under 1.

    Returns:
        The chance line and each pair's p-value, the pair counted among its draws
        (Phipson and Smyth 2010), so no p-value is zero.
    """
    if not 0 < quantile < 1 or draws < 1:
        raise ValueError(
            f"the quantile is between 0 and 1 and the draws at least 1, not {quantile} "
            f"and {draws}"
        )
    named = {
        element: n
        for n, element in enumerate(
            sorted({e for zone in zones for e in elements(zone)})
        )
    }
    rows = [{named[element] for element in elements(zone)} for zone in zones]
    pairs = [(i, j) for i in range(len(rows)) for j in range(i + 1, len(rows))]
    if not pairs:
        return Chance(None, {}, draws, quantile)
    held = _row_swaps(rows)
    seen = {(i, j): held[i][j] for i, j in pairs}
    near = Counter[tuple[int, int]]()
    pooled = Counter[int]()
    shuffled = [set(row) for row in rows]
    curveball(shuffled, rng, BURN_IN * len(rows))
    for _v in range(draws):
        curveball(shuffled, rng, len(rows))
        table = _row_swaps(shuffled)
        for i, j in pairs:
            drawn = table[i][j]
            pooled[drawn] += 1
            near[i, j] += drawn <= seen[i, j]
    total = draws * len(pairs)
    counted = 0
    line = None
    for swapped in sorted(pooled):
        counted += pooled[swapped]
        if line is None and counted >= quantile * total:
            line = swapped
    return Chance(
        line, {pair: (near[pair] + 1) / (draws + 1) for pair in pairs}, draws, quantile
    )


QUANTILE = running.Parameter(
    "quantile",
    float,
    0.05,
    "The share of pairs of shuffled lists that come within the chance line",
)
DRAWS = running.Parameter(
    "draws", int, 200, "How many shuffled tables the chance line is learned from"
)


def chances(
    grouped: Mapping[tuple[str, str], Sequence[Held]], context: running.Context
) -> dict[tuple[str, str], Chance]:
    """Learn each population's chance line from its main decks.

    Each population draws from its own stream of the run's seed.

    Raises:
        Refused: The quantile is not between 0 and 1, or the draws are fewer than one.
    """
    seed = context.seed or 0
    try:
        return {
            key: chance(
                [each.main for each in members],
                statistics.stream(seed, n),
                context.parameters[DRAWS.name],
                context.parameters[QUANTILE.name],
            )
            for n, (key, members) in enumerate(grouped.items())
        }
    except ValueError as e:
        raise running.Refused(str(e)) from e


def chance_decisions(context: running.Context) -> list[Decision]:
    """Return the decisions behind a chance line, with the values this run used."""
    return [
        Decision(
            "The chance line",
            f"the swaps that {context.parameters[QUANTILE.name]:g} of shuffled pairs "
            "come within",
            "learned from each population's own lists, shuffled by curveball trades "
            "that keep each list's size and each card's number of lists",
            "A different quantile, given as a parameter: a higher one calls more pairs "
            "nearer than chance.",
        ),
        Decision(
            "The default quantile",
            str(QUANTILE.default),
            "the conventional 5 % level: a pair this near would be one of the nearest "
            "5 % of unrelated pairs",
            "A use that needs fewer false calls (lower) or more found pairs (higher).",
        ),
        Decision(
            "The draws",
            f"{context.parameters[DRAWS.name]}, after {BURN_IN} rounds of trades, one "
            "round between draws",
            "the smallest p-value is one over the draws plus one, so 200 draws resolve "
            "p-values down to 0.005, a tenth of the 5 % level; a round is one trade a "
            "list",
            "A population with many pairs, whose adjusted p-values need finer ones; "
            "the draws are a parameter.",
        ),
        Decision(
            "A card's copies",
            "each copy an element of its own, the second copy of a card a different "
            "element from the first",
            "it keeps a four-of apart from a one-of in every measure",
            "Nothing: without it, swaps would miss changes in copies.",
        ),
    ]


CHANCE_SOURCES = [
    Source(
        "Strona, Nappo, Boccacci, Fattorini, and San-Miguel-Ayanz, 'A fast and "
        "unbiased procedure to randomize ecological binary matrices with fixed row and "
        "column totals', Nature Communications 5, 2014",
        "https://doi.org/10.1038/ncomms5114",
    ),
    Source(
        "Phipson and Smyth, 'Permutation P-values Should Never Be Zero', Statistical "
        "Applications in Genetics and Molecular Biology 9(1), 2010",
        "https://doi.org/10.2202/1544-6115.1585",
    ),
]
