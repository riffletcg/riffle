"""A list read, matched to a release's items, and checked against a format, all by the core.

The grammar of list text, how a line is matched to an item, and every rule of a format are
the core's, so a list reads and checks the same here as in the apps and on the website. What
is wrong with a list comes back as problems, codes with parameters; ``describe`` gives the
words for one.
"""

import json
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

import riffle_core

import riffle.curation as curation
from riffle.common import messages
from riffle.common.errors import RiffleError
from riffle.lists.release import Card, Release

PAPER = "paper"


class UnknownFormat(RiffleError):
    """A format a game has no definition of, by its name or any of its aliases."""


@dataclass(frozen=True)
class Line:
    """One line of a resolved list: a count of an item in a section.

    ``card`` is None for a line that matched no item; ``name`` is then the line's own words.
    """

    section: str
    count: int
    name: str
    item_id: str | None
    product_id: str | None
    card: Card | None

    @property
    def top(self) -> str:
        """Return the section the line is in at the top: ``main`` for ``main/lands``."""
        return self.section.split("/")[0]


def parse(text: str, game: str) -> riffle_core.ListText:
    """Read list text into entries, with a problem for each line that cannot be read."""
    return riffle_core.parse_list(game, text)


def resolve(listed: riffle_core.ListText, release: Release) -> riffle_core.ResolvedList:
    """Match each entry of a list to an item and a printing of a release."""
    return riffle_core.resolve_list(listed, list(release.names), list(release.products), release.build_id)


def lines(resolved: riffle_core.ResolvedList, release: Release) -> list[Line]:
    """Return a resolved list's lines, each with the card it matched."""
    return [
        Line(
            each.entry.section,
            each.entry.count,
            release.name(each.item_id, each.entry.name),
            each.item_id,
            each.product_id,
            release.cards.get(each.item_id or ""),
        )
        for each in resolved.entries
    ]


def definition(game: str, name: str, curated: Path | None = None) -> curation.Format:
    """Return a game's format by its name or an alias, in any case.

    Raises:
        UnknownFormat: The game has no format of that name.
    """
    known = curation.formats(game, curated)
    wanted = name.lower().replace(" ", "")
    for each in known.values():
        if wanted == each.format or wanted in each.aliases:
            return each
    raise UnknownFormat(f"{game} has no format {name!r}; it has {', '.join(sorted(known))}")


def check(
    resolved: riffle_core.ResolvedList,
    format: str,
    release: Release,
    *,
    market: str | None = None,
    curated: Path | None = None,
) -> riffle_core.Check:
    """Check a resolved list against a format of its game.

    Args:
        resolved: The list, as ``resolve`` returns it.
        format: The format, by its name or an alias.
        release: The release the list was resolved against, whose rows the check reads.
        market: Where the list is played; the format's first market, or paper, when not given.
        curated: The curation folder; the checkout's own when not given.

    Raises:
        UnknownFormat: The game has no such format.
    """
    held = definition(release.game, format, curated)
    where = market or (held.markets[0] if held.markets else PAPER)
    document = json.dumps(held.document())
    return riffle_core.check_list(resolved, document, release.rows(), where, release.build_id)


def describe(problems: Iterable[riffle_core.Problem]) -> list[str]:
    """Return the words for each problem, in order."""
    return [messages.text(each.code, dict(each.params)) for each in problems]
