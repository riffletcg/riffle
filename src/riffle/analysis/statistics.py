"""The one way an estimate is stated: with its sample, its interval, and its method.

Every estimate carries the size of its sample and the unit counted, a 95 % interval, and
the name and version of the method that gave the interval. A proportion's interval is
the Wilson score interval, which keeps its coverage for small samples and for rates near
0 or 1, where the textbook interval does not (Brown, Cai, and DasGupta, "Interval
Estimation for a Binomial Proportion", Statistical Science 16(2), 2001). Any other
statistic's is a percentile bootstrap of at least 2,000 replicates that resamples the
unit that is independent: the match, never the game inside it.

A sample of nothing gives an unknown estimate, never zero. A ranking sorts by the lower
bound of the interval. A cell under a stated count is marked as too few and still shown
with its interval. Whether a cell built from consented data may be published at all is
curation's rule, ``Quality.publishable``, which the release step applies too. Cells
picked out of many as different are picked by the Benjamini–Hochberg procedure, which
controls the false discovery rate ("Controlling the False Discovery Rate", Journal of
the Royal Statistical Society B 57(1), 1995).

The bootstrap draws from the Mersenne Twister, one stream per replicate, seeded from the
run's seed and the replicate's index, so a result does not depend on the order or the
number of threads its replicates are computed in. Only ``random()`` is drawn from, whose
sequence Python keeps the same from one version to the next.
"""

import random
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass

import riffle_core

from riffle.common import hashing

LEVEL = 0.95
REPLICATES = 2000
GENERATOR = "mt19937/sha256-stream/1"
BOOTSTRAP = "percentile-bootstrap"
METHOD_VERSION = "1"
COLUMNS = ("interval_low", "interval_high", "method", "method_version")


@dataclass(frozen=True)
class Estimate:
    """A statistic with what it takes to read it."""

    value: float | None
    """None when unknown: a sample of nothing estimates nothing."""
    n: int
    unit: str
    """What n counts: games, matches, lists, players, packs, or events."""
    interval_low: float | None
    interval_high: float | None
    method: str
    method_version: str = METHOD_VERSION

    def __post_init__(self) -> None:
        """Refuse an estimate that does not name what its sample counts."""
        if not self.unit:
            raise ValueError("an estimate names the unit its sample counts")

    def few(self, below: int) -> bool:
        """Say whether the sample is under a stated count.

        Such a cell is marked as too few.
        """
        return self.n < below


def wilson(successes: int, n: int, unit: str) -> Estimate:
    """Estimate a proportion from successes out of n, with its Wilson score interval.

    The core computes the estimate.

    Returns:
        The estimate; unknown, with no value and no interval, when n is zero.
    """
    if not 0 <= successes <= n:
        raise ValueError(f"{successes} successes out of {n} is not a count")
    found = riffle_core.wilson(successes, n)
    return Estimate(
        found.value,
        n,
        unit,
        found.interval_low,
        found.interval_high,
        found.method,
        found.method_version,
    )


def stream(seed: int, index: int) -> random.Random:
    """Return one replicate's or game's generator, from the run's seed and its index."""
    return random.Random(int(hashing.sha256(f"{seed}:{index}".encode()), 16))  # noqa: S311


def bootstrap[T](
    units: Sequence[T],
    statistic: Callable[[Sequence[T]], float],
    unit: str,
    seed: int,
    replicates: int = REPLICATES,
) -> Estimate:
    """Estimate a statistic of independent units with its percentile bootstrap interval.

    Each replicate draws as many units as there are, with replacement, and draws them
    whole: a unit that holds several rows, as a match holds its games, is drawn with all
    of them or not at all.

    Args:
        units: The independent units: lists, matches, players, or events.
        statistic: Computes the statistic from a sample of units; it must be defined for
            every resample.
        unit: What a unit is.
        seed: The run's seed.
        replicates: How many resamples to draw, at least 2,000.

    Returns:
        The statistic of the units as they are, with the middle 95 % of its replicates.
        It is unknown when there are no units, and has no interval when there is one,
        which has no spread to resample.
    """
    if replicates < REPLICATES:
        raise ValueError(
            f"a bootstrap takes at least {REPLICATES} replicates, not {replicates}"
        )
    n = len(units)
    if n == 0:
        return Estimate(None, 0, unit, None, None, BOOTSTRAP)
    value = statistic(units)
    if n == 1:
        return Estimate(value, 1, unit, None, None, BOOTSTRAP)
    drawn = sorted(
        statistic(_resample(units, stream(seed, index))) for index in range(replicates)
    )
    tail = (1 - LEVEL) / 2
    return Estimate(
        value, n, unit, _quantile(drawn, tail), _quantile(drawn, 1 - tail), BOOTSTRAP
    )


def _resample[T](units: Sequence[T], rng: random.Random) -> list[T]:
    return [units[int(rng.random() * len(units))] for _v in units]


def _quantile(ordered: Sequence[float], q: float) -> float:
    """Return a quantile of sorted values, on the line between the two nearest."""
    at = q * (len(ordered) - 1)
    below = int(at)
    above = min(below + 1, len(ordered) - 1)
    return ordered[below] + (ordered[above] - ordered[below]) * (at - below)


def rank[K](estimates: Mapping[K, Estimate]) -> list[K]:
    """Rank cells by the lower bounds of their intervals, highest first.

    A small sample cannot lead on luck this way. Cells whose bound is unknown come last,
    and ties keep the order given.
    """

    def lower(cell: K) -> tuple[bool, float]:
        low = estimates[cell].interval_low
        return low is not None, low or 0.0

    return sorted(estimates, key=lower, reverse=True)


def benjamini_hochberg(p_values: Sequence[float]) -> list[float]:
    """Adjust the p-values of every cell tested, to control the false discovery rate.

    Returns:
        Each cell's adjusted value, in the order given: the lowest rate at which the
        procedure picks the cell out. The cells at or under the stated rate are the
        discoveries.
    """
    count = len(p_values)
    adjusted = [1.0] * count
    least = 1.0
    largest_first = sorted(range(count), key=lambda cell: p_values[cell], reverse=True)
    for place, cell in enumerate(largest_first):
        least = min(least, p_values[cell] * count / (count - place))
        adjusted[cell] = least
    return adjusted


def check_columns(columns: Iterable[str], sample: str = "n") -> None:
    """Refuse a table of estimates lacking its sample size, its interval, or its method.

    Args:
        columns: The table's column names.
        sample: The column that holds the sample size, where a table names it for the
            unit counted, as ``games``.

    Raises:
        ValueError: A column is missing; the message names each.
    """
    held = set(columns)
    missing = [name for name in (sample, *COLUMNS) if name not in held]
    if missing:
        raise ValueError(
            f"a table of estimates carries {', '.join(missing)}; this one does not"
        )
