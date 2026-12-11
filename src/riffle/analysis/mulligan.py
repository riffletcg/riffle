"""Each list's exact London mulligan, against Karsten's keep rule and never taking one.

A list is read as five kinds of card: lands, and spells by mana value 1, 2, 3, and 4 or
more. A hand is how many of each it holds. Under the London mulligan a player draws
seven, and keeps or shuffles and draws seven again; a hand kept after k mulligans puts k
cards on the bottom, of the player's choosing. A kept hand is worth the mana it spends
over the first turns, playing a land a turn and casting the spells that spend the most,
plus a share of the cost of each spell still in hand at the end, averaged exactly over
every order of the draws. Backward induction over the mulligans gives the best policy:
keep when the best bottoming of a hand is worth at least what drawing again is expected
to be worth.

In Commander the first mulligan is free and the player draws on the first turn, as in
any game of more than two players. A seeded Monte Carlo of the best policy checks each
exact value.
"""

import itertools
import math
import random
from collections.abc import Iterator, Sequence
from dataclasses import dataclass
from functools import cache
from typing import Any

from riffle.analysis import charts, mana, statistics
from riffle.analysis.report import SHOWN, Decision, Report, Source, Table
from riffle.analysis.running import LISTS, Analysis, Context, Parameter
from riffle.lists import Kept

COSTS = (1, 2, 3, 4)
"""The mana value of each kind of spell.

A spell of more counts as the last, one of none as the first."""
MOST_MULLIGANS = 3
"""The most mulligans taken; the hand after the last is kept."""
REFERENCE = ("a reference deck: 60 cards, 24 lands, midrange", (24, 4, 12, 12, 8))
"""A 60-card deck of 24 lands and 4, 12, 12, and 8 spells of mana value 1 to 4.

It is solved in every run."""
RULES_SOURCE = Source(
    "Magic: The Gathering Comprehensive Rules, 103.5 (mulligans) and 103.8 (the first "
    "draw)",
    "https://magic.wizards.com/en/rules",
)


@dataclass(frozen=True)
class Rules:
    """How games start: the mulligans' bottoms in order, and whether turn one draws."""

    bottoms: tuple[int, ...]
    draw_first: bool

    @classmethod
    def of(cls, commander: bool, on_the_play: bool) -> "Rules":
        """Return the rules of Commander, or a two-player game on the play or draw."""
        if commander:
            return cls((0, *range(MOST_MULLIGANS + 1)), True)
        return cls(tuple(range(MOST_MULLIGANS + 1)), not on_the_play)

    @property
    def free(self) -> bool:
        """Say whether the first mulligan is free: the first two looks bottom none."""
        return self.bottoms[:2] == (0, 0)


@dataclass(frozen=True)
class Value:
    """A kept hand's worth: the turns counted, and the share of a held spell's cost."""

    turns: int = 6
    hold: float = 0.25


@dataclass(frozen=True)
class Solved:
    """A deck solved: each policy's expected value and its rates of a first mulligan.

    It also holds the policy itself.

    ``exact`` holds the value of each look from the first on, and one of nothing after
    the last.
    """

    exact: tuple[float, ...]
    karsten: float
    never: float
    rate_exact: float
    rate_karsten: float


def compositions(total: int, limits: Sequence[int]) -> Iterator[tuple[int, ...]]:
    """Yield every way to take so many cards with at most so many of each kind."""
    if not limits:
        if total == 0:
            yield ()
        return
    for count in range(min(total, limits[0]), -1, -1):
        for rest in compositions(total - count, limits[1:]):
            yield (count, *rest)


def chance(hand: Sequence[int], counts: Sequence[int]) -> float:
    """Return the chance of drawing exactly this hand from a deck of these counts."""
    ways = math.prod(
        math.comb(held, taken) for held, taken in zip(counts, hand, strict=True)
    )
    return ways / math.comb(sum(counts), sum(hand))


@cache
def best_spend(
    mana_in_play: int, spells: tuple[int, ...]
) -> tuple[int, tuple[int, ...]]:
    """Return the most mana a hand's spells can spend, and the casts that spend it.

    Among casts that spend as much, the one casting the most spells is taken.
    """
    best = (0, 0, (0,) * len(spells))
    for cast in itertools.product(*(range(held + 1) for held in spells)):
        spend = sum(cost * count for cost, count in zip(COSTS, cast, strict=True))
        if spend <= mana_in_play:
            best = max(best, (spend, sum(cast), cast))
    return best[0], best[2]


@cache
def _expected(
    turn: int,
    in_play: int,
    hand: tuple[int, ...],
    library: tuple[int, ...],
    draw_first: bool,
    value: Value,
) -> float:
    """Return the mana spent from this turn on.

    Draw if this turn draws, play a land, cast, and go on.
    """
    if turn > value.turns:
        return value.hold * sum(
            cost * count for cost, count in zip(COSTS, hand[1:], strict=True)
        )
    if turn == 1 and not draw_first:
        return _play(turn, in_play, hand, library, draw_first, value)
    total = sum(library)
    return sum(
        left
        / total
        * _play(
            turn,
            in_play,
            _plus(hand, kind, 1),
            _plus(library, kind, -1),
            draw_first,
            value,
        )
        for kind, left in enumerate(library)
        if left
    )


def _play(
    turn: int,
    in_play: int,
    hand: tuple[int, ...],
    library: tuple[int, ...],
    draw_first: bool,
    value: Value,
) -> float:
    if hand[0]:
        hand, in_play = _plus(hand, 0, -1), in_play + 1
    spend, cast = best_spend(in_play, hand[1:])
    left = (
        hand[0],
        *(held - count for held, count in zip(hand[1:], cast, strict=True)),
    )
    return spend + _expected(turn + 1, in_play, left, library, draw_first, value)


def _plus(counts: tuple[int, ...], kind: int, by: int) -> tuple[int, ...]:
    return (*counts[:kind], counts[kind] + by, *counts[kind + 1 :])


def keep_value(
    kept: Sequence[int], library: Sequence[int], draw_first: bool, value: Value
) -> float:
    """Return what a kept hand is worth, exactly over every order of the draws."""
    return _expected(1, 0, tuple(kept), tuple(library), draw_first, value)


def best_bottom(
    hand: Sequence[int], k: int, library: Sequence[int], draw_first: bool, value: Value
) -> tuple[float, tuple[int, ...]]:
    """Return the best value of a hand after bottoming k cards, and the hand kept."""
    kept = (
        tuple(held - put for held, put in zip(hand, bottom, strict=True))
        for bottom in compositions(k, hand)
    )
    return max((keep_value(each, library, draw_first, value), each) for each in kept)


def karsten_bottom(hand: Sequence[int], k: int) -> tuple[int, ...]:
    """Return the cards Karsten's rule puts on the bottom, the costliest spell first.

    With one to bottom, a spell if the hand holds three or more, else a land; with two,
    two spells if four or more, a spell and a land if three, else two lands; with three,
    toward three lands and one spell. His spells have no cost, so which spell goes is
    this analysis's choice.
    """
    lands, spells = hand[0], sum(hand[1:])
    if k == 0:
        return (0,) * len(hand)
    if k == 1:
        put_spells = 1 if spells >= 3 else 0
    elif k == 2:
        put_spells = 2 if spells >= 4 else 1 if spells == 3 else 0
    else:
        put_spells = k - max(0, min(k, lands - 3))
    put_spells = max(min(put_spells, spells), k - lands)
    bottom = [k - put_spells, *(0 for _v in COSTS)]
    for kind in range(len(COSTS), 0, -1):
        bottom[kind] = min(put_spells, hand[kind])
        put_spells -= bottom[kind]
    return tuple(bottom)


def karsten_keeps(kept: Sequence[int], k: int, free: bool = False) -> bool:
    """Say whether Karsten's rule keeps a hand, by its lands after bottoming k cards.

    Args:
        kept: The hand after bottoming, by kind, lands first.
        k: The cards bottomed.
        free: Whether the hand is the seven before a free mulligan, which his rule
            also sends back with two lands.
    """
    if free:
        return kept[0] not in (0, 1, 2, 6, 7)
    mulligans = {0: (0, 1, 6, 7), 1: (0, 1, 5, 6), 2: (0, 1, 5)}
    return kept[0] not in mulligans.get(k, ())


def solve(counts: Sequence[int], rules: Rules, value: Value) -> Solved:
    """Solve a deck by backward induction over the mulligans.

    Karsten's rule and never mulliganing are scored as well.
    """
    hands = list(compositions(mana.HAND, counts))
    held = [
        (
            hand,
            chance(hand, counts),
            tuple(c - h for c, h in zip(counts, hand, strict=True)),
        )
        for hand in hands
    ]
    looks = len(rules.bottoms)
    exact, karsten = [0.0] * (looks + 1), [0.0] * (looks + 1)
    first: dict[tuple[int, ...], tuple[bool, bool]] = {}
    for look in range(looks - 1, -1, -1):
        k, last = rules.bottoms[look], look == looks - 1
        for hand, p, library in held:
            best, _kept = best_bottom(hand, k, library, rules.draw_first, value)
            keep = last or best >= exact[look + 1]
            exact[look] += p * (best if keep else exact[look + 1])
            theirs = tuple(
                h - b for h, b in zip(hand, karsten_bottom(hand, k), strict=True)
            )
            keeps = last or karsten_keeps(theirs, k, look == 0 and rules.free)
            worth = keep_value(theirs, library, rules.draw_first, value)
            karsten[look] += p * (worth if keeps else karsten[look + 1])
            if look == 0:
                first[hand] = (keep, keeps)
    never = sum(
        p * keep_value(hand, library, rules.draw_first, value)
        for hand, p, library in held
    )
    return Solved(
        tuple(exact),
        karsten[0],
        never,
        sum(p for hand, p, _l in held if not first[hand][0]),
        sum(p for hand, p, _l in held if not first[hand][1]),
    )


def play(
    counts: Sequence[int],
    rules: Rules,
    value: Value,
    solved: Solved,
    rng: random.Random,
) -> float:
    """Play one game of the best policy on a shuffled deck and return the mana spent."""
    cards = [kind for kind, count in enumerate(counts) for _v in range(count)]
    for look, k in enumerate(rules.bottoms):
        rng.shuffle(cards)
        hand = tuple(cards[: mana.HAND].count(kind) for kind in range(len(counts)))
        library = tuple(c - h for c, h in zip(counts, hand, strict=True))
        best, kept = best_bottom(hand, k, library, rules.draw_first, value)
        if look == len(rules.bottoms) - 1 or best >= solved.exact[look + 1]:
            break
    held, in_play, spent = list(kept), 0, 0
    drawn = iter(cards[mana.HAND :])
    for turn in range(1, value.turns + 1):
        if turn > 1 or rules.draw_first:
            held[next(drawn)] += 1
        if held[0]:
            held[0] -= 1
            in_play += 1
        spend, cast = best_spend(in_play, tuple(held[1:]))
        held[1:] = [have - count for have, count in zip(held[1:], cast, strict=True)]
        spent += spend
    return spent + value.hold * sum(
        cost * count for cost, count in zip(COSTS, held[1:], strict=True)
    )


def check(
    counts: Sequence[int],
    rules: Rules,
    value: Value,
    solved: Solved,
    seed: int,
    first: int,
    games: int,
) -> tuple[float, float]:
    """Return the best policy's Monte Carlo mean over the games, and its standard error.

    Game n is dealt from ``statistics.stream(seed, first + n)``, so a list's check does
    not depend on the others'.
    """
    spent = [
        play(counts, rules, value, solved, statistics.stream(seed, first + n))
        for n in range(games)
    ]
    mean = sum(spent) / games
    spread = math.sqrt(sum((each - mean) ** 2 for each in spent) / (games - 1))
    return mean, spread / math.sqrt(games)


@dataclass(frozen=True)
class Deck:
    """A list as the solver reads it: counts by kind, rules, and the cards left out."""

    name: str
    format: str | None
    counts: tuple[int, ...]
    commander: bool
    left_out: int


def read(kept: Kept) -> Deck:
    """Read a main deck into lands and spells by mana value, capped at the last kind."""
    counts = [0] * (1 + len(COSTS))
    left_out = 0
    for each in mana.entries(kept):
        if each.card is None:
            left_out += each.copies
        elif mana.is_land(each.card):
            counts[0] += each.copies
        else:
            counts[min(max(mana.mana_value(each.card), COSTS[0]), COSTS[-1])] += (
                each.copies
            )
    return Deck(kept.name, kept.format, tuple(counts), mana.commander(kept), left_out)


def analyse(
    decks: Sequence[Deck], value: Value, on_the_play: bool, games: int, seed: int
) -> Report:
    """Solve each list and the reference deck, and check each by Monte Carlo.

    Then write the report.
    """
    rows: list[tuple[Any, ...]] = []
    checks: list[tuple[Any, ...]] = []
    gains: list[tuple[str, float]] = []
    reference = Deck(REFERENCE[0], None, REFERENCE[1], False, 0)
    for number, deck in enumerate((reference, *decks)):
        rules = Rules.of(deck.commander, on_the_play)
        start = (
            "commander: first mulligan free, draws on turn one"
            if deck.commander
            else ("on the play" if on_the_play else "on the draw")
        )
        base = (
            deck.name,
            deck.format,
            sum(deck.counts),
            *deck.counts,
            deck.left_out,
            start,
        )
        if sum(deck.counts) < mana.HAND + value.turns:
            rows.append((*base, *(None,) * 8, "fewer cards than a hand and its draws"))
        else:
            solved = solve(deck.counts, rules, value)
            exact = solved.exact[0]
            gains.append((deck.name, round(exact - solved.karsten, 6)))
            rows.append(
                (
                    *base,
                    round(exact, 6),
                    round(solved.karsten, 6),
                    round(solved.never, 6),
                    round(exact - solved.karsten, 6),
                    round(exact - solved.never, 6),
                    round(solved.rate_exact, 6),
                    round(solved.rate_karsten, 6),
                    round(exact - solved.exact[1], 6),
                    "",
                )
            )
            mean, error = check(
                deck.counts, rules, value, solved, seed, number * games, games
            )
            checks.append(
                (
                    deck.name,
                    games,
                    round(exact, 6),
                    round(mean, 6),
                    round(error, 6),
                    round(mean - 1.96 * error, 6),
                    round(mean + 1.96 * error, 6),
                    "monte-carlo-standard-error",
                    statistics.METHOD_VERSION,
                    abs(mean - exact) <= 3 * error,
                )
            )
            _expected.cache_clear()
    tables = [
        Table(
            "lists",
            "A row a list, the reference deck first: its cards, its lands and spells "
            "of mana value 1, 2, 3, and 4 or more, the cards left out, how its games "
            "start; the expected value of the best policy, of Karsten's rule, and of "
            "never mulliganing, in mana spent plus the share of held spells; the best "
            "policy's gain over each; the chance each policy mulligans the first hand; "
            "and what the first mulligan costs under the best policy.",
            (
                "list",
                "format",
                "cards",
                "lands",
                "spells_1",
                "spells_2",
                "spells_3",
                "spells_4_plus",
                "left_out",
                "start",
                "exact",
                "karsten",
                "never",
                "gain_over_karsten",
                "gain_over_never",
                "mulligan_rate_exact",
                "mulligan_rate_karsten",
                "mulligan_cost",
                "note",
            ),
            rows,
        ),
        Table(
            "check",
            "A row a list solved: the games played by the best policy, the exact "
            "value, the Monte Carlo mean, its standard error, the mean less and plus "
            "1.96 standard errors, the method, and whether the mean is within three "
            "standard errors of the exact value.",
            (
                "list",
                "n",
                "exact",
                "monte_carlo",
                "standard_error",
                "interval_low",
                "interval_high",
                "method",
                "method_version",
                "within_three_errors",
            ),
            checks,
            estimates=True,
        ),
    ]
    plotted = sorted(gains, key=lambda pair: -pair[1])[:SHOWN]
    drawn = [
        charts.Chart(
            "gain_over_karsten",
            "Gain of the best mulligan policy over Karsten's rule",
            "Horizontal bars, one a list, of how much more the exact mulligan policy "
            "is expected to be worth than Karsten's keep rule, in mana spent over "
            f"{value.turns} turns plus {value.hold:g} of each held spell's cost; the "
            f"largest is {plotted[0][1]:.3f}, for {plotted[0][0]}.",
            "Each bar's length is the best policy's value less the rule's; its value "
            "is written at its end.",
            "Bars compare one number across lists along a common scale.",
            "The value counts mana spent, not games won, and reads spells by mana "
            f"value alone, not colour. The chart shows the {len(plotted)} lists with "
            "the largest gain; the table holds every list.",
            charts.bars(
                "Gain of the best mulligan policy over Karsten's rule",
                "Bars of each list's gain in expected mana spent from the exact "
                "mulligan policy over Karsten's rule.",
                "gain in expected mana spent",
                [charts.Bar(name, gain) for name, gain in plotted],
            ),
            "lists",
        )
    ]
    within = sum(1 for row in checks if row[-1])
    summary = [
        f"Lists read: {len(decks)}, besides the reference deck; decks solved, the "
        f"reference among them: {len(gains)}. A kept hand is worth the mana it spends "
        f"over {value.turns} turns plus {value.hold:g} of the cost of each spell still "
        "in hand.",
        "Every value of the policies is exact, summed over every hand and every order "
        f"of the draws. The Monte Carlo check plays {games:,} games a deck; {within} "
        f"of {len(checks)} means are within three standard errors of the exact value.",
    ]
    return Report(
        "The London mulligan",
        summary,
        tables,
        drawn,
        _decisions(value),
        [mana.KARSTEN_SOURCE, RULES_SOURCE],
        seed=seed,
        generator=statistics.GENERATOR,
    )


def _decisions(value: Value) -> list[Decision]:
    return [
        Decision(
            "Kinds of card",
            "lands, and spells of mana value 1, 2, 3, and 4 or more; a spell of none "
            "counts as 1",
            "five kinds keep every hand's value exact in seconds; a spell of 5 or more "
            "is rarely cast within the turns counted",
            "Splitting the costly spells further, at a cost in time",
        ),
        Decision(
            "The value of a kept hand",
            f"mana spent over turns 1 to {value.turns}, plus {value.hold:g} of each "
            "held spell's cost",
            "mana spent rewards a hand that curves out; the held share keeps a hand of "
            "costly spells from counting nothing",
            "The turns and hold parameters",
        ),
        Decision(
            "Play",
            "a land a turn when one is in hand, then the casts that spend the most "
            "mana, the most spells among equals",
            "the simplest play that spends mana well, the same in the exact sum and in "
            "the Monte Carlo",
            "A value function that weighs what a spell does",
        ),
        Decision(
            "Mulligans",
            f"at most {MOST_MULLIGANS}; the hand after the last is kept",
            "a fourth mulligan is almost never the better choice, and the solve stays "
            "small",
            "Allowing more",
        ),
        Decision(
            "Commander",
            "a list of the format commander, or with a commander, takes its first "
            "mulligan free and draws on turn one",
            "the rules for games of more than two players",
            "A Commander game of two players",
        ),
        Decision(
            "Karsten's rule",
            "mulligan seven cards with 0, 1, 6, or 7 lands, and the seven before a "
            "free mulligan with 0, 1, 2, 6, or 7; six with 0, 1, 5, or 6; five with 0, "
            "1, or 5; keep four; bottom spells or lands as his rule says, the "
            "costliest spell first",
            "the rule Karsten's 2022 tables of coloured sources assume, stated in "
            "that article; which spell goes is this analysis's choice, since his have "
            "no cost",
            "Another published rule",
        ),
        Decision(
            "Cards left out",
            "a line that matched no card; the deck solved is the cards matched",
            "a card's kind is unknown without its card",
            "Resolving the line",
        ),
        Decision(
            "The Monte Carlo check's interval",
            "the mean plus and minus 1.96 standard errors of independent games",
            "the games are independent draws from the run's streams, and thousands of "
            "them make the mean's error normal",
            "A small number of games, which would call for the bootstrap",
        ),
    ]


def run(context: Context) -> Report:
    """Solve the mulligan of every chosen list of a game whose cards cost resources."""
    held = context.parameters
    paid = mana.games()
    value = Value(int(held["turns"]), float(held["hold"]))
    decks = [read(kept) for kept in context.lists() if kept.game in paid]
    return analyse(
        decks,
        value,
        bool(held["on_the_play"]),
        int(held["games"]),
        int(context.seed or 0),
    )


ANALYSIS = Analysis(
    "mulligan",
    "The exact London mulligan for each list, against Karsten's keep rule and never "
    "mulliganing.",
    LISTS,
    run,
    (
        Parameter(
            "turns", int, Value.turns, "The turns a kept hand's mana is counted over."
        ),
        Parameter(
            "hold",
            float,
            Value.hold,
            "What a spell still in hand at the end is worth, as a share of its cost.",
        ),
        Parameter(
            "on_the_play",
            bool,
            True,
            "Start on the play; false for the draw. Commander always draws.",
        ),
        Parameter("games", int, 20_000, "Games the Monte Carlo check plays a deck."),
    ),
    seeded=True,
)
