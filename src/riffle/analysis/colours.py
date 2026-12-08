"""Colours: each Magic list's colour identity and its share of coloured pips by colour.

A list's colour identity is every colour in the colour identities of the cards it plays,
written in the game's own order, white, blue, black, red, green, and never the
alphabet's. Its pips are the coloured mana symbols in its cards' costs, every face of a
card counted, a copy at a time. A hybrid pip such as {W/U} is half of each of its
colours; a Phyrexian pip such as {R/P}, and a pip such as {2/W} that two generic mana
can pay, is wholly its colour. The sideboard is left out of both, since it is not what
the list plays first. Across the lists, each colour is counted by the lists whose
identity holds it.
"""

import re
from collections import Counter, defaultdict
from dataclasses import dataclass

from riffle.analysis import charts, running
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context
from riffle.common.colours import WUBRG, in_order
from riffle.lists import Kept

MAGIC = "mtg"
SIDEBOARD = "sideboard"
COLOURLESS = "colourless"
_PIP = re.compile(r"\{([^}]*)\}")


@dataclass(frozen=True)
class Coloured:
    """A list's colour identity in the game's order and its coloured pips by colour."""

    identity: tuple[str, ...]
    pips: dict[str, float]

    @property
    def shares(self) -> dict[str, float | None]:
        """Return each colour's share of coloured pips; None for a list with none."""
        count = sum(self.pips.values())
        return {
            colour: self.pips.get(colour, 0.0) / count if count else None
            for colour in WUBRG
        }


def pips(cost: str) -> dict[str, float]:
    """Return a cost's coloured pips by colour, splitting a hybrid pip evenly."""
    found: dict[str, float] = defaultdict(float)
    for symbol in _PIP.findall(cost.upper()):
        colours = [part for part in symbol.split("/") if part in WUBRG]
        for colour in colours:
            found[colour] += 1 / len(colours)
    return dict(found)


def coloured(kept: Kept) -> Coloured:
    """Return a list's colour identity and its coloured pips, its sideboard left out."""
    identity: set[str] = set()
    found: dict[str, float] = defaultdict(float)
    for line in kept.lines:
        if line.card is not None and line.top != SIDEBOARD:
            identity |= {
                str(colour).upper()
                for colour in line.card.fields.get("color_identity") or ()
            }
            for colour, count in pips(
                str(line.card.fields.get("mana_cost") or "")
            ).items():
                found[colour] += count * line.count
    return Coloured(tuple(in_order(identity)), dict(found))


def run(context: Context) -> Report:
    """Colour every Magic list, and count the lists that play each colour."""
    kept = context.lists(MAGIC)
    done = [(each, coloured(each)) for each in kept]
    playing = Counter(colour for _each, found in done for colour in found.identity)
    bars = [Bar(colour, playing[colour]) for colour in WUBRG]
    alt = (
        "How many lists play each colour: "
        + "; ".join(f"{bar.label}, {bar.value:.0f}" for bar in bars)
        + "."
    )
    return Report(
        "Colours",
        [
            f"Magic lists read: {len(kept)}. Colours are given in the game's order: "
            "white, blue, black, red, and green."
        ],
        [
            Table(
                "lists",
                "One row a list: its colour identity, its coloured pips, and each "
                "colour's share of them; the shares are empty for a list with no "
                "coloured pip. The sideboard is left out.",
                ("list", "identity", "coloured pips", *WUBRG),
                [
                    (
                        each.name,
                        "".join(found.identity) or COLOURLESS,
                        sum(found.pips.values()),
                        *found.shares.values(),
                    )
                    for each, found in done
                ],
            ),
            Table(
                "colours",
                f"One row a colour, in the game's order: how many of the {len(kept)} "
                "lists have it in their colour identity.",
                ("colour", "lists"),
                [(bar.label, bar.value) for bar in bars],
            ),
        ],
        [
            Chart(
                "colours",
                "Lists that play each colour",
                alt,
                "Each bar is one colour, in the game's order from the top: white, "
                "blue, black, red, green. Its length is the number of lists whose "
                "colour identity holds it.",
                "Five counts read best as five bars, kept in the order players read "
                "colours in.",
                "A list of two colours counts toward both, so the bars can sum to more "
                "than the lists.",
                charts.bars("Lists that play each colour", alt, "lists", bars),
                "colours",
            )
        ]
        if kept
        else [],
        [
            Decision(
                "The order of colours",
                "white, blue, black, red, green",
                "the game's own order, as its rules list the colours",
                "Nothing within Magic.",
            ),
            Decision(
                "A hybrid pip",
                "half of each of its colours; a Phyrexian or two-generic pip, wholly "
                "its colour",
                "either colour pays a hybrid pip, so neither is owed it alone",
                "A reason to count what a list's lands must make, which the mana-base "
                "analysis does.",
            ),
            Decision(
                "The sideboard",
                "left out",
                "it is not what the list plays first",
                "A question about the colours a list can turn to after sideboarding.",
            ),
        ],
        [
            Source(
                "Magic: The Gathering Comprehensive Rules, 105 (colours), 107.4 (mana "
                "symbols), and 903.4 (colour identity)",
                "https://magic.wizards.com/en/rules",
            )
        ],
    )


ANALYSIS = Analysis(
    "colours",
    "Each Magic list's colour identity and the share of its coloured pips in each "
    "colour, and how many lists play each colour.",
    running.LISTS,
    run,
)
