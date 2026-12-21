"""How often a list's lands cast its spells on curve, and the best split of those lands.

A list's lands fall into classes by the mana each makes. A spell is cast on curve when,
by the turn its mana value names, the cards seen hold as many lands as its mana value
and those lands can pay its coloured pips. The chance of that given enough lands is the
core's exact multivariate hypergeometric (``riffle_core.castable``), over the cards seen
by that turn (``riffle_core.cards_seen``), with no mulligan; a Commander list draws on
its first turn, as the starting player of a game of more than two does. A list is
scored by the copies-weighted mean of that chance over its spells, and by the least of
it.

The best split keeps the list's land count and its land classes and moves lands between
the classes that make a colour, up to how many copies of each land a list may hold. A
land that makes no colour keeps its count. Every split is tried when there are few;
otherwise a local search moves one land at a time from the list's own split and from the
split heaviest in lands making several colours. The gain is the best split's mean less
the list's own.

Karsten's 2022 tables of coloured sources are the comparison: for each list whose size
has a column in them, how many sources the list's own split and the best split fall
short by.
"""

import itertools
import math
from collections import Counter, defaultdict
from collections.abc import Iterator, Sequence
from dataclasses import dataclass
from fractions import Fraction
from functools import cache
from typing import Any

import riffle_core

from riffle.analysis import charts, mana
from riffle.analysis.mana import Requirement
from riffle.analysis.report import SHOWN, Decision, Report, Source, Table
from riffle.analysis.running import LISTS, Analysis, Context, Parameter
from riffle.common.colours import WUBRG
from riffle.lists import Kept

ENUMERATE_UP_TO = 4000
"""The most splits tried one by one; a list with more is searched."""
SINGLETON_CAP, PLAYSET_CAP = 1, 4
"""The most copies of a land that is not basic, in a singleton list and in another."""
# Karsten's 2022 tables (mana.KARSTEN_SOURCE): the coloured sources a spell of this mana
# value needs for this many pips of one colour, in a 60-card deck with 20, 25, and 30
# lands, an 80-card deck of 35 lands, a 99-card Commander deck of 41, and a 40-card deck
# of 17. Every cell is the article's.
KARSTEN = {
    (1, 1): {"60/20": 12, "60/25": 14, "60/30": 15, "80": 19, "99": 19, "40": 9},
    (2, 1): {"60/20": 11, "60/25": 13, "60/30": 14, "80": 18, "99": 19, "40": 9},
    (3, 1): {"60/20": 10, "60/25": 12, "60/30": 13, "80": 16, "99": 18, "40": 8},
    (4, 1): {"60/20": 9, "60/25": 10, "60/30": 12, "80": 15, "99": 16, "40": 7},
    (5, 1): {"60/20": 8, "60/25": 9, "60/30": 11, "80": 14, "99": 15, "40": 6},
    (6, 1): {"60/20": 7, "60/25": 9, "60/30": 10, "80": 12, "99": 14, "40": 6},
    (2, 2): {"60/20": 18, "60/25": 21, "60/30": 23, "80": 28, "99": 30, "40": 14},
    (3, 2): {"60/20": 15, "60/25": 18, "60/30": 21, "80": 25, "99": 28, "40": 12},
    (4, 2): {"60/20": 13, "60/25": 16, "60/30": 19, "80": 23, "99": 26, "40": 11},
    (5, 2): {"60/20": 12, "60/25": 15, "60/30": 17, "80": 20, "99": 23, "40": 10},
    (6, 2): {"60/20": 11, "60/25": 13, "60/30": 16, "80": 19, "99": 22, "40": 9},
    (7, 2): {"60/20": 10, "60/25": 12, "60/30": 15, "80": 17, "99": 20, "40": 8},
    (3, 3): {"60/20": 19, "60/25": 23, "60/30": 27, "80": 32, "99": 36, "40": 16},
    (4, 3): {"60/20": 17, "60/25": 21, "60/30": 24, "80": 29, "99": 33, "40": 14},
    (5, 3): {"60/20": 15, "60/25": 19, "60/30": 22, "80": 26, "99": 30, "40": 13},
    (6, 3): {"60/20": 14, "60/25": 17, "60/30": 20, "80": 24, "99": 28, "40": 11},
    (7, 3): {"60/20": 12, "60/25": 16, "60/30": 19, "80": 22, "99": 26, "40": 10},
    (4, 4): {"60/20": 20, "60/25": 24, "60/30": 29, "80": 34, "99": 39, "40": 17},
    (5, 4): {"60/20": 18, "60/25": 22, "60/30": 26, "80": 31, "99": 36, "40": 15},
}
SIXTY = "60"
SIXTY_LANDS = (20, 25, 30)
"""The land counts of Karsten's 60-card columns, between which a list interpolates."""
CALIBRATED = (("60/25", 60, 25, False), ("99", 99, 41, True), ("40", 40, 17, False))
"""The columns the calibration reproduces: deck size, lands, and whether Commander."""


@dataclass(frozen=True)
class Spell:
    """A list's spell: its copies, its written cost, and what the core reads of it."""

    name: str
    copies: int
    cost: str
    need: Requirement


@dataclass(frozen=True)
class LandClass:
    """A list's lands making the same mana, and how far a split may move their count."""

    makes: frozenset[str]
    count: int
    floor: int
    cap: int | None
    """The most lands of the class a split holds; None for a class with a basic land."""
    names: tuple[str, ...]


@dataclass(frozen=True)
class Deck:
    """A list for the method: its size, land classes, spells, and what it left out."""

    name: str
    game: str
    format: str | None
    cards: int
    classes: tuple[LandClass, ...]
    spells: tuple[Spell, ...]
    left_out: tuple[tuple[str, int, str], ...]
    """Each card left out: its name, its copies, and why."""
    commander: bool = False
    """Whether it is played as Commander, whose first turn draws."""

    @property
    def lands(self) -> int:
        """Return how many lands the list runs."""
        return sum(each.count for each in self.classes)

    @property
    def own(self) -> tuple[int, ...]:
        """Return the list's own split of its lands among its classes."""
        return tuple(each.count for each in self.classes)


@dataclass(frozen=True)
class Chance:
    """The chance a spell is cast on curve given enough lands, and of enough lands.

    The first is kept exact and as a float.
    """

    value: float
    exact: str
    enough: float


@dataclass(frozen=True)
class Searched:
    """A list's best split, its mean, and how it was found.

    It was found by trying every split or by search.
    """

    counts: tuple[int, ...]
    mean: float
    how: str


@dataclass(frozen=True)
class Settings:
    """The parameters every chance of a run is computed under."""

    on_the_play: bool = True
    turn_offset: int = 0
    enumerate_up_to: int = ENUMERATE_UP_TO


def read(kept: Kept) -> Deck:
    """Read a list's main deck into land classes and spells, and what it left out."""
    entries = mana.entries(kept)
    singleton = all(
        each.copies == 1
        for each in entries
        if each.card is None or not mana.is_basic(each.card)
    )
    lands = [
        each.card
        for each in entries
        if each.card is not None and mana.is_land(each.card)
    ]
    identity = mana.identity(kept)
    classes: dict[frozenset[str], list[mana.Entry]] = defaultdict(list)
    spells, left_out = [], []
    for each in entries:
        if each.card is None:
            left_out.append((each.name, each.copies, "it matched no card"))
        elif mana.is_land(each.card):
            classes[mana.made(each.card, lands, identity)].append(each)
        else:
            cost = mana.front(each.card.fields.get("mana_cost"))
            need = mana.requirement(cost)
            if need is None:
                left_out.append(
                    (
                        each.name,
                        each.copies,
                        "its cost has a pip the core's cost cannot hold",
                    )
                )
            elif need.value == 0:
                left_out.append((each.name, each.copies, "it costs nothing on curve"))
            else:
                spells.append(Spell(each.name, each.copies, cost, need))
    return Deck(
        kept.name,
        kept.game,
        kept.format,
        sum(each.copies for each in entries),
        tuple(_land_class(made, held, singleton) for made, held in classes.items()),
        tuple(spells),
        tuple(left_out),
        mana.commander(kept),
    )


def _land_class(
    made: frozenset[str], held: list[mana.Entry], singleton: bool
) -> LandClass:
    count = sum(each.copies for each in held)
    names = tuple(each.name for each in held)
    if not made & set(WUBRG):
        return LandClass(made, count, count, count, names)
    if any(each.card is not None and mana.is_basic(each.card) for each in held):
        return LandClass(made, count, 0, None, names)
    most = SINGLETON_CAP if singleton else PLAYSET_CAP
    return LandClass(
        made, count, 0, sum(max(most, each.copies) for each in held), names
    )


@cache
def _castable(
    cards: int,
    sources: tuple[tuple[tuple[str, ...], int], ...],
    need: Requirement,
    seen: int,
) -> Chance:
    found = riffle_core.castable(
        cards,
        [riffle_core.Source(list(made), count) for made, count in sources],
        riffle_core.Cost(dict(need.kinds), need.generic, []),
        min(seen, cards),
    )
    if found.castable is None:
        raise ValueError(f"the core refused the chance of {need}: {found.problems}")
    enough = found.enough_sources
    given = found.given_enough
    if given is None:
        return Chance(0.0, "0", 0.0 if enough is None else enough.value)
    return Chance(
        given.value,
        f"{given.numerator}/{given.denominator}",
        enough.value if enough else 0.0,
    )


def chance(
    deck: Deck, counts: Sequence[int], spell: Spell, settings: Settings
) -> Chance:
    """Return the chance a spell is cast on curve given enough lands, under a split."""
    sources: Counter[tuple[str, ...]] = Counter()
    for each, count in zip(deck.classes, counts, strict=True):
        if count:
            sources[
                tuple(
                    kind
                    for kind, _n in spell.need.kinds
                    if mana.colours(kind) & each.makes
                )
            ] += count
    turn = spell.need.value + settings.turn_offset
    on_the_play = settings.on_the_play and not deck.commander
    seen = riffle_core.cards_seen(mana.HAND, turn, on_the_play).cards
    return _castable(deck.cards, tuple(sorted(sources.items())), spell.need, seen)


def score(deck: Deck, counts: Sequence[int], settings: Settings) -> tuple[float, float]:
    """Return the mean chance over a list's spells under a split, and the least.

    The mean is weighted by copies.
    """
    found = [
        (spell.copies, chance(deck, counts, spell, settings).value)
        for spell in deck.spells
    ]
    if not found:
        return 0.0, 0.0
    copies = sum(weight for weight, _p in found)
    return sum(weight * p for weight, p in found) / copies, min(p for _w, p in found)


def splits(
    total: int, caps: Sequence[int | None], floors: Sequence[int]
) -> Iterator[tuple[int, ...]]:
    """Yield every split of so many lands among classes with these caps and floors."""
    if not caps:
        if total == 0:
            yield ()
        return
    top = total if caps[0] is None else min(total, caps[0])
    for count in range(top, floors[0] - 1, -1):
        for rest in splits(total - count, caps[1:], floors[1:]):
            yield (count, *rest)


def count_splits(total: int, caps: Sequence[int | None], floors: Sequence[int]) -> int:
    """Count the splits of so many lands among classes with these caps and floors.

    The splits are counted without listing them.
    """
    ways = [1] + [0] * total
    for cap, floor in zip(caps, floors, strict=True):
        top = total if cap is None else min(cap, total)
        ways = [
            sum(ways[have - count] for count in range(floor, min(top, have) + 1))
            for have in range(total + 1)
        ]
    return ways[total]


def _corner(deck: Deck) -> tuple[int, ...]:
    """Return the split filling first the classes making most colours, floors kept."""
    counts = [each.floor for each in deck.classes]
    left = deck.lands - sum(counts)
    order = sorted(
        range(len(counts)), key=lambda at: -len(deck.classes[at].makes & set(WUBRG))
    )
    for at in order:
        cap = deck.classes[at].cap
        take = left if cap is None else min(left, cap - counts[at])
        counts[at] += take
        left -= take
    return tuple(counts)


def best_split(deck: Deck, settings: Settings) -> Searched:
    """Return the split with the highest mean chance, never worse than the list's own.

    Every split is tried when there are at most ``settings.enumerate_up_to``; otherwise
    a local search moves one land at a time from the list's own split and from the
    corner heaviest in lands making several colours, and keeps the better end.
    """
    caps = [each.cap for each in deck.classes]
    floors = [each.floor for each in deck.classes]
    best = Searched(deck.own, score(deck, deck.own, settings)[0], "enumerated")
    if count_splits(deck.lands, caps, floors) <= settings.enumerate_up_to:
        for counts in splits(deck.lands, caps, floors):
            mean = score(deck, counts, settings)[0]
            if mean > best.mean:
                best = Searched(counts, mean, "enumerated")
        return best
    best = Searched(best.counts, best.mean, "searched")
    for start in (deck.own, _corner(deck)):
        counts, mean = start, score(deck, start, settings)[0]
        moved = True
        while moved:
            moved = False
            for take, give in itertools.permutations(range(len(counts)), 2):
                cap = caps[give]
                if counts[take] > floors[take] and (cap is None or counts[give] < cap):
                    trial = list(counts)
                    trial[take] -= 1
                    trial[give] += 1
                    held = score(deck, trial, settings)[0]
                    if held > mean:
                        counts, mean, moved = tuple(trial), held, True
                        break
        if mean > best.mean:
            best = Searched(counts, mean, "searched")
    return best


def karsten_column(cards: int) -> str | None:
    """Return the column of Karsten's tables for a list size; None for one they lack."""
    return {40: "40", 60: SIXTY, 80: "80", 99: "99", 100: "99"}.get(cards)


def threshold(value: int, pips: int, column: str, lands: int) -> int:
    """Return the sources Karsten's tables ask for in a list of so many lands.

    A 60-card list reads his 20-, 25-, and 30-land columns linearly interpolated by its
    lands, as his article suggests, and clamped to them; the sources are rounded up to
    a whole land. Another column is read as it stands.
    """
    if column != SIXTY:
        return _row(value, pips, column)
    held = min(max(lands, SIXTY_LANDS[0]), SIXTY_LANDS[-1])
    low, high = next(
        pair for pair in itertools.pairwise(SIXTY_LANDS) if held <= pair[1]
    )
    fewer, more = (_row(value, pips, f"{SIXTY}/{each}") for each in (low, high))
    return math.ceil(fewer + Fraction(more - fewer, high - low) * (held - low))


def _row(value: int, pips: int, column: str) -> int:
    """Return the sources one column of Karsten's tables asks for.

    A cost the table lacks reads the nearest cheaper row with as many pips.
    """
    for cheaper in range(value, 0, -1):
        if (cheaper, pips) in KARSTEN:
            return KARSTEN[(cheaper, pips)][column]
    return max(
        row[column] for (_v, held), row in KARSTEN.items() if held <= pips
    ) + 2 * max(0, pips - 4)


def shortfall(deck: Deck, counts: Sequence[int], column: str) -> int:
    """Return how far a split falls short of Karsten's tables, over every spell.

    The shortfall is counted in copies times sources.

    Each kind of pip needs the sources the table gives for its count and the spell's
    mana value, one more for a spell of several colours, and the pips together need the
    sources making any of their colours that the table gives for all of them.
    """

    def sources(made: frozenset[str]) -> int:
        return sum(
            count
            for each, count in zip(deck.classes, counts, strict=True)
            if each.makes & made
        )

    missing = 0
    for spell in deck.spells:
        kinds = spell.need.kinds
        extra = 1 if len(kinds) > 1 else 0
        value = spell.need.value
        for kind, pips in kinds:
            missing += spell.copies * max(
                0,
                threshold(value, pips, column, deck.lands)
                + extra
                - sources(mana.colours(kind)),
            )
        if len(kinds) > 1:
            every = frozenset().union(*(mana.colours(kind) for kind, _n in kinds))
            together = sum(pips for _k, pips in kinds)
            needed = threshold(value, together, column, deck.lands) + extra
            missing += spell.copies * max(0, needed - sources(every))
    return missing


def calibration(
    settings: Settings,
) -> list[tuple[str, int, int, int, int | None, str, int | None]]:
    """Return, for each row of Karsten's tables, the fewest sources reaching his target.

    His target is (89 + mana value) %, and the chance is computed exactly.

    Each row is a cost of one colour in a deck of so many lands, the rest making
    nothing; the chance is the core's, given enough lands, with no mulligan, and the
    Commander column draws on its first turn.

    Returns:
        A row a cost and column: the column, the mana value, the pips, Karsten's number,
        the fewest sources that reach the target exactly, that chance as a fraction, and
        the fewest less Karsten's number.
    """
    rows = []
    for (value, pips), held in sorted(
        KARSTEN.items(), key=lambda pair: (pair[0][1], pair[0][0])
    ):
        need = Requirement(value - pips, (("W", pips),))
        spell = Spell(mana.written(need), 1, mana.written(need), need)
        for column, cards, lands, commander in CALIBRATED:
            reaching = (
                (count, found.exact)
                for count in range(lands + 1)
                if (
                    found := chance(
                        _two(cards, count, lands, spell, commander),
                        (count, lands - count),
                        spell,
                        settings,
                    )
                ).value
                >= (89 + value) / 100
            )
            fewest, exact = next(reaching, (None, ""))
            rows.append(
                (
                    column,
                    value,
                    pips,
                    held[column],
                    fewest,
                    exact,
                    None if fewest is None else fewest - held[column],
                )
            )
    return rows


def _two(cards: int, count: int, lands: int, spell: Spell, commander: bool) -> Deck:
    """Return a one-spell deck whose lands make white or nothing, as Karsten assumes."""
    white = LandClass(frozenset("W"), count, 0, None, ("W",))
    rest = LandClass(
        frozenset(), lands - count, lands - count, lands - count, ("none",)
    )
    return Deck("calibration", "", None, cards, (white, rest), (spell,), (), commander)


def _split(deck: Deck, counts: Sequence[int]) -> str:
    return ", ".join(
        f"{mana.label(each.makes)} {count}"
        for each, count in zip(deck.classes, counts, strict=True)
    )


def analyse(decks: Sequence[Deck], settings: Settings) -> Report:
    """Score each list's own split and its best, and write the report."""
    lists: list[tuple[Any, ...]] = []
    spells: list[tuple[Any, ...]] = []
    gains: list[tuple[str, float]] = []
    by_value: dict[int, list[float]] = defaultdict(lambda: [0, 0.0, 0.0])
    for deck in decks:
        best = best_split(deck, settings)
        mean, least = score(deck, deck.own, settings)
        column = karsten_column(deck.cards)
        if deck.spells:
            gains.append((deck.name, round(best.mean - mean, 6)))
        lists.append(
            (
                deck.name,
                deck.format,
                deck.cards,
                deck.lands,
                len(deck.classes),
                sum(spell.copies for spell in deck.spells),
                sum(copies for _name, copies, _why in deck.left_out),
                round(mean, 6) if deck.spells else None,
                round(least, 6) if deck.spells else None,
                round(best.mean, 6) if deck.spells else None,
                round(best.mean - mean, 6) if deck.spells else None,
                _split(deck, deck.own),
                _split(deck, best.counts),
                best.how,
                column,
                shortfall(deck, deck.own, column) if column else None,
                shortfall(deck, best.counts, column) if column else None,
            )
        )
        for spell in deck.spells:
            now = chance(deck, deck.own, spell, settings)
            then = chance(deck, best.counts, spell, settings)
            spells.append(
                (
                    deck.name,
                    spell.name,
                    spell.copies,
                    spell.cost,
                    spell.need.value,
                    spell.need.value + settings.turn_offset,
                    round(now.enough, 6),
                    round(now.value, 6),
                    now.exact,
                    round(then.value, 6),
                )
            )
            held = by_value[spell.need.value]
            held[0] += spell.copies
            held[1] += spell.copies * now.value
            held[2] += spell.copies * then.value
    curve = [
        (value, int(copies), round(own / copies, 6), round(best / copies, 6))
        for value, (copies, own, best) in sorted(by_value.items())
    ]
    calibrated = calibration(Settings())
    tables = [
        Table(
            "lists",
            "A row a list: its cards in the main deck, its lands, its land classes, "
            "its spells and the cards left out (copies); the copies-weighted mean and "
            "the least chance over its spells of casting each on curve given enough "
            "lands, under its own split and the best; the gain; each split as land "
            "class and count; whether the best was found by trying every split or by "
            "search; and the Karsten column and shortfall (copies times sources) of "
            "each split.",
            (
                "list",
                "format",
                "cards",
                "lands",
                "land_classes",
                "spells",
                "left_out",
                "mean_now",
                "least_now",
                "mean_best",
                "gain",
                "split_now",
                "split_best",
                "found_by",
                "karsten_column",
                "karsten_shortfall_now",
                "karsten_shortfall_best",
            ),
            lists,
        ),
        Table(
            "spells",
            "A row a spell of a list: its copies, its cost, its mana value and the "
            "turn it is cast on, the chance of enough lands by that turn, the chance "
            "it is cast given enough lands under the list's own split (as a float and "
            "as the core's exact fraction), and under the best split.",
            (
                "list",
                "spell",
                "copies",
                "cost",
                "mana_value",
                "turn",
                "enough_lands",
                "chance_now",
                "chance_now_exact",
                "chance_best",
            ),
            spells,
        ),
        Table(
            "by_mana_value",
            "A row a mana value: the copies of spells of it over every list, and their "
            "copies-weighted mean chance of being cast on curve given enough lands, "
            "under each list's own split and its best.",
            ("mana_value", "copies", "chance_now", "chance_best"),
            curve,
        ),
        Table(
            "calibration",
            "A row a cost of one colour in Karsten's tables and a column of them: his "
            "sources, the fewest sources whose exact chance given enough lands, on the "
            "play with no mulligan (drawing on turn one in the 99-card Commander "
            "column), reaches (89 + mana value) %, that chance as a fraction, and the "
            "difference.",
            (
                "column",
                "mana_value",
                "pips",
                "karsten",
                "exact",
                "exact_chance",
                "difference",
            ),
            calibrated,
        ),
    ]
    plotted = sorted(gains, key=lambda pair: -pair[1])[:SHOWN]
    drawn = []
    if plotted:
        drawn.append(
            charts.Chart(
                "gain",
                "Gain from the best split, by list",
                "Horizontal bars, one a list, of how much the best split of the same "
                "lands raises the copies-weighted mean chance of casting the list's "
                f"spells on curve; the largest is {plotted[0][1]:.4f}, for "
                f"{plotted[0][0]}.",
                "Each bar's length is the gain, the best split's mean less the list's "
                "own; a bar at zero means the list's own split is already the best. "
                "The value is written at the bar's end.",
                "Bars compare one number across lists, which a reader reads along a "
                "common scale.",
                "A gain is in chance, not in games won; it counts spells only, so "
                "lands that do more than make mana, and spells left out, are not "
                f"weighed. The chart shows the {len(plotted)} lists with the largest "
                "gain; the table holds every list.",
                charts.bars(
                    "Gain from the best split, by list",
                    "Bars of each list's gain in mean chance of casting on curve from "
                    "the best split of its lands.",
                    "gain in mean chance",
                    [charts.Bar(name, gain) for name, gain in plotted],
                ),
                "lists",
            )
        )
    if curve:
        drawn.append(
            charts.Chart(
                "chance_by_mana_value",
                "Chance of casting on curve, by mana value",
                "Two lines over mana value: the copies-weighted mean chance of casting "
                "a spell on curve given enough lands, under each list's own split and "
                "under its best split.",
                "Read across for a mana value; the gap between the lines is what the "
                "best splits add at that mana value. Each line is labelled at its "
                "right end.",
                "A line shows how the chance moves with mana value, which is ordered.",
                "The mean pools every list's spells, so a mana value with few copies "
                "rests on few lists; the copies are in the table.",
                charts.line(
                    "Chance of casting on curve, by mana value",
                    "Lines of the mean chance of casting on curve by mana value, own "
                    "split and best split.",
                    "mana value",
                    "chance given enough lands",
                    [
                        charts.Series(
                            "own split", [(float(row[0]), row[2]) for row in curve]
                        ),
                        charts.Series(
                            "best split", [(float(row[0]), row[3]) for row in curve]
                        ),
                    ],
                ),
                "by_mana_value",
            )
        )
    play = "on the play" if settings.on_the_play else "on the draw"
    summary = [
        f"Lists read: {len(decks)}, of which {len(gains)} have a spell to cast; spells "
        f"scored: {len(spells)}. Each spell is cast on the turn of its mana value plus "
        f"{settings.turn_offset}, {play}, with no mulligan; a Commander list draws on "
        "turn one.",
        "Every chance is exact: the core's multivariate hypergeometric, as a fraction "
        "in lowest terms, shown to six places. Nothing is sampled.",
    ]
    if gains:
        mean_gain = sum(gain for _name, gain in gains) / len(gains)
        summary.append(
            "The mean gain from the best split, over the lists with a spell, is "
            f"{mean_gain:.4f}."
        )
    return Report(
        "Mana bases",
        summary,
        tables,
        drawn,
        _decisions(settings),
        [
            mana.KARSTEN_SOURCE,
            Source(
                "Riffle's exact cast-on-curve chance",
                "riffle_core.castable and riffle_core.cards_seen",
            ),
        ],
    )


def _decisions(settings: Settings) -> list[Decision]:
    return [
        Decision(
            "The chance scored",
            "cast on curve given enough lands, on the play unless the parameter says "
            "the draw, no mulligan; a Commander list draws on turn one",
            "the core's chance is exact without a mulligan; Karsten's tables also "
            "condition on enough lands, but after his London mulligan rule, and the "
            "calibration table shows the two agree on every cost of 60 and 40 cards "
            "but a one-drop",
            "A question about missing land drops, which the spells table's "
            "enough_lands column answers",
        ),
        Decision(
            "Turn a spell is cast on",
            f"its mana value plus {settings.turn_offset}",
            "on curve means the turn of its mana value; the offset is the turn_offset "
            "parameter",
            "Asking for a spell one turn late",
        ),
        Decision(
            "A card with faces",
            "read by its front face's cost and type",
            "the face a card is cast or played by on curve",
            "Scoring the cheaper face of a split card, or a land on the back of a card",
        ),
        Decision(
            "Hybrid, Phyrexian, X, and {C} pips",
            "a hybrid pip is a kind any land of either colour pays; Phyrexian is "
            "generic; X is nothing; {C} needs a land making C",
            "the core's cost names kinds and generic mana, and pairs pips with lands "
            "by Hall's condition, so hybrid stays exact",
            "A Phyrexian pip a deck would rather pay with mana than life",
        ),
        Decision(
            "Spells left out",
            "a cost with {2/W}-style or snow pips, more than six kinds, or no mana "
            "value; a line that matched no card",
            "the core's cost cannot hold them, or there is nothing to cast on curve; "
            "each list counts them in left_out",
            "A cost the core learns to hold",
        ),
        Decision(
            "Land classes",
            "lands grouped by the mana the catalog says each makes (produced_mana), "
            "but for the four kinds of land below",
            "the mana a land makes is what pays a pip",
            "A land whose coloured mana pays only some spells, such as Cavern of "
            "Souls, Unclaimed Territory, or Ancient Ziggurat, which counts every "
            "colour the catalog says for every spell, since a class makes the same "
            "mana for each; a land that chooses its colour as it enters, such as a "
            "Thriving land or Uncharted Haven, which counts as a source of every "
            "colour, where Karsten counts a Pathway, a like choice, as two-thirds of "
            "one in a deck of three colours or more with heavy requirements in several",
        ),
        Decision(
            "Lands that search for lands",
            "a land that makes nothing itself and searches its library for lands "
            "makes every colour the list's lands it can find make: those of the land "
            "types its rules text names, duals included, or any basic for one such as "
            "Evolving Wilds that finds only basics",
            "Karsten's 2022 article, under How to account for fetchlands or "
            "Pathways, counts a fetch as a full source of any colour it might fetch",
            "His two-thirds of a source for a land that finds only basics in a deck "
            "of three colours or more, the turn a land enters tapped, and a fetch's "
            "life",
        ),
        Decision(
            "Lands that make the commander's colours",
            "a land that adds a colour in its commander's colour identity, such as "
            "Command Tower, makes the commanders' identity in a Commander list, or "
            "the main deck's when it names no commander, and nothing in another list",
            "that is what such a land can make in each game",
            "A Commander list whose commander is not among its lines",
        ),
        Decision(
            "Lands that make what an opponent's lands could",
            "a land such as Exotic Orchard makes the commanders' identity in a "
            "Commander list, as a land that makes the commander's colours does, and "
            "no colour in another list",
            "Karsten's 2022 article, under How to account for Treasure generators or "
            "opponent-dependent effects, counts it in a four-player pod of unknown "
            "colours as three-fourths of a source of any colour, which is a full "
            "source to the nearest whole land; he gives no count for one opponent, so "
            "no source is decided here: an opponent of two colours makes two of the "
            "five, and none before a first land",
            "Knowing what colours the opponents play, or a core that counts part of a "
            "source: a Commander list's Orchard is overstated by a fourth of one",
        ),
        Decision(
            "Lands that make what another of your lands could",
            "a land such as Reflecting Pool, Cactus Preserve, Horizon of Progress, or "
            "Gond Gate makes no colour, keeping the colourless mana the catalog says, "
            "and keeps its count in every split",
            "Karsten's article does not say, so decided here: such a land copies a "
            "colour another land in play makes, so it never casts a spell of one "
            "coloured pip that the others could not. Played exactly, in a 60-card list "
            "of 4 Reflecting Pools, 8 Islands, and 8 Mountains, counting the list's "
            "colours overstates {U} by 16 points and this count is exact",
            "A spell of two coloured pips or more, which such a land helps cast: on "
            "that list this count understates {U}{U} by 23 points, and the list's "
            "colours overstate it by 4",
        ),
        Decision(
            "Lands that make no colour",
            "keep their count in every split",
            "they cannot pay a coloured pip, so moving them only changes the land "
            "count",
            "A list whose colourless lands are a choice to weigh",
        ),
        Decision(
            "Copies of a land",
            f"basic lands without limit; others at most {PLAYSET_CAP}, or "
            f"{SINGLETON_CAP} in a list that holds every card but basics once, or the "
            "list's own count if more",
            "the deck-building rules of constructed and singleton formats",
            "A format with another limit",
        ),
        Decision(
            "Split search",
            f"every split when there are at most {settings.enumerate_up_to}, else a "
            "local search from the list's own split and from the split heaviest in "
            "lands making several colours",
            "a few thousand splits take seconds a list; the tests check the search "
            "against trying every split",
            "The enumerate_up_to parameter",
        ),
        Decision(
            "Karsten's comparison",
            "his column by deck size (40, 60, 80, 99 or 100), one more source for a "
            "spell of several colours; a 60-card list's sources interpolated linearly "
            "between his 20-, 25-, and 30-land columns by its lands, clamped to them, "
            "and rounded up to a whole land",
            "Karsten's 2022 tables; under How to deal with decks that have very few "
            "or very many lands, the article gives the 20- and 30-land columns and "
            "suggests interpolating between them, and gives no rule for rounding or "
            "for counts outside them",
            "A deck size his tables have no column for, which gets no comparison",
        ),
    ]


def run(context: Context) -> Report:
    """Score the mana base of every chosen list of a game whose cards cost resources."""
    settings = Settings(
        bool(context.parameters["on_the_play"]),
        int(context.parameters["turn_offset"]),
        int(context.parameters["enumerate_up_to"]),
    )
    paid = mana.games()
    return analyse(
        [read(kept) for kept in context.lists() if kept.game in paid], settings
    )


ANALYSIS = Analysis(
    "mana-base",
    "How often each list's lands cast its spells on curve, exactly, and the best split "
    "of the same lands.",
    LISTS,
    run,
    (
        Parameter(
            "on_the_play",
            bool,
            True,
            "Cast on the play; false for the draw, which sees one card more.",
        ),
        Parameter(
            "turn_offset",
            int,
            0,
            "Turns after its mana value a spell is cast on; 0 is on curve.",
        ),
        Parameter(
            "enumerate_up_to",
            int,
            ENUMERATE_UP_TO,
            "The most splits tried one by one before searching.",
        ),
    ),
)
