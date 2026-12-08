"""Export a build's lists, cards, and formats as notes in a folder the owner names.

The owner's lists are read from the build's private dataset, his copies from its ledger,
and the cards, prices, and standings from its public datasets. Each list's page goes
where the list's name puts it, in ``<folder>/_generated/<name>-data.md``; each linked
card's page in ``_generated/cards/``, and each format's in ``_generated/formats/``, at
the top.
"""

from collections import defaultdict
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from datetime import date
from pathlib import Path
from typing import Any

import riffle.build as build
import riffle.collection as collection
import riffle.lists as lists
from riffle.common.errors import Unreadable
from riffle.common.links import UNSAFE, key, safe_name, targets
from riffle.curation import Format
from riffle.lists import Kept
from riffle.notes import pages
from riffle.notes.writing import GENERATED, Exported, Folder, old, prune, read, write

CARDS = "cards"
FORMATS = "formats"
SELL = "sell"
PAPER = "paper"
ALL = "all"
"""The market of a standing that holds in every market."""
USD, TIX = "USD", "TIX"


@dataclass(frozen=True)
class Known:
    """What a build says of the cards the lists can name.

    Attributes:
        cards: Each card a list may hold, with its game, by item.
        printings: Each printing's item, and its set code and number, by product.
    """

    cards: Mapping[str, tuple[str, lists.Card]]
    printings: Mapping[str, tuple[str, str]]


@dataclass
class Using:
    """A format the lists name, and the pages of the lists that name it."""

    format: Format
    lists: list[tuple[str, Kept]] = field(default_factory=list)


def _known(games: Iterable[str], build_id: str, root: Path | None) -> Known:
    cards: dict[str, tuple[str, lists.Card]] = {}
    printings: dict[str, tuple[str, str]] = {}
    for game in games:
        held = lists.release(game, build_id, root=root)
        collectible = {each.item_id for each in held.names}
        cards |= {
            item: (game, card)
            for item, card in held.cards.items()
            if item in collectible
        }
        printings |= {
            each.product_id: (
                each.item_id,
                f"{each.set_code.upper()} {each.collector_number}",
            )
            for each in held.products
        }
    return Known(cards, printings)


def _place(name: str) -> tuple[Path, str]:
    """Return where a list's page goes, under the folder of notes, and the page's name.

    The name is cut at each slash and each part made safe, so no page lands outside the
    folder.
    """
    parts = [UNSAFE.sub("", each).strip() for each in name.split("/")]
    parts = [each for each in parts if each not in ("", ".", "..")] or ["list"]
    return Path(*parts[:-1], GENERATED), f"{parts[-1]}-data"


def _checked(
    kept: lists.Kept, build_id: str, root: Path | None
) -> tuple[str, list[str], Format | None]:
    """Return what a list's check came to in a sentence.

    Also return the words for each problem, and the format.
    """
    if kept.format is None:
        return "The list names no format, so it is not checked.", [], None
    try:
        named = lists.definition(kept.game, kept.format)
    except lists.UnknownFormat:
        return (
            f"Its game has no format {kept.format}, so the list is not checked.",
            [],
            None,
        )
    held = lists.release(kept.game, build_id, root=root)
    resolved = lists.resolve(
        lists.parse(lists.write(kept.lines, "arena"), kept.game), held
    )
    problems = lists.describe(lists.check(resolved, named.format, held).problems)
    said = f"Checked against {named.name}: " + (
        f"{len(problems)} problem{'s' * (len(problems) != 1)}."
        if problems
        else "nothing is wrong."
    )
    return said, problems, named


def _prices(
    build_id: str, printings: Mapping[str, tuple[str, str]], root: Path | None
) -> dict[str, pages.Price]:
    """Return each card's lowest sell price of any printing on its newest day.

    Prices are in dollars and tix.
    """
    try:
        rows = [
            row
            for row in build.rows(build_id, "market", "prices", root=root)
            if row["kind"] == SELL
        ]
    except Unreadable:
        return {}
    day = max((row["date"] for row in rows), default=date.min)
    priced = {}
    for currency in (USD, TIX):
        found = collection.newest(rows, currency)
        offers: dict[str, list[tuple[str, str]]] = defaultdict(list)
        for each in found:
            offers[printings.get(each[0], ("", ""))[0]].append(each)
        offers.pop("", None)
        priced[currency] = collection.cheapest(found, offers)
    return {
        item: pages.Price(day, priced[USD].get(item), priced[TIX].get(item))
        for item in sorted(priced[USD].keys() | priced[TIX].keys())
    }


def _linked(found: Folder, kept: Iterable[lists.Kept], known: Known) -> dict[str, str]:
    """Return, by item, each linked card that may name its own page, with the name.

    A card is linked by a list's line or by a person's note; a card whose page's name a
    person's note already has gets none, so its links open that note.
    """
    named = {
        key(safe_name(card.name)): item
        for item, (_game, card) in sorted(known.cards.items(), reverse=True)
    }
    items = {
        line.card.item_id
        for each in kept
        for line in each.lines
        if line.card is not None
    }
    items |= {
        named[key(target)]
        for text in found.people.values()
        for target in targets(text)
        if key(target) in named
    }
    taken = {key(note.stem) for note in found.people}
    names = {
        item: safe_name(known.cards[item][1].name)
        for item in items
        if item in known.cards
    }
    return {
        item: name for item, name in sorted(names.items()) if key(name) not in taken
    }


def _format_pages(
    path: Path,
    using: Mapping[tuple[str, str], Using],
    build_id: str,
    root: Path | None,
    done: Exported,
) -> None:
    """Write each format's page, with each card of its lists.

    Each card is at its standing in the format's first market.
    """
    standing = {
        (row["game_id"], row["format"], row["item_id"], row["market"]): row["status"]
        for row in build.rows(build_id, "catalog", "legalities", root=root)
    }
    for (game, format), each in sorted(using.items()):
        market = each.format.markets[0] if each.format.markets else PAPER
        items = {
            line.item_id: line.name
            for _name, kept in each.lists
            for line in kept.lines
            if line.card is not None
        }
        said = []
        for item, card in sorted(items.items(), key=lambda pair: pair[1]):
            status = standing.get((game, format, item, market)) or standing.get(
                (game, format, item, ALL)
            )
            said.append((card, (status or "unknown").replace("_", " ").capitalize()))
        text = pages.format_page(
            each.format.name, game, format, [name for name, _kept in each.lists], said
        )
        write(path / GENERATED / FORMATS / f"{format}.md", text, done)


def export(
    build_id: str, path: Path, *, cards: bool = True, root: Path | None = None
) -> Exported:
    """Write a page per owner's list, each card linked, and per format the lists name.

    Args:
        build_id: The build to read; ``current`` for the build each dataset is read from
            now.
        path: The folder of notes. Only its ``_generated`` folders are written.
        cards: Whether to write a page for each linked card; when not, those pages are
            removed.
        root: The data directory; the one in use when not given.

    Returns:
        What was written, left alone, pruned, and could not be read.

    Raises:
        NotWritten: A page could not be written.
        Unreadable: The build is not kept.
    """
    done = Exported()
    found = read(path, done)
    kept = lists.owned(build_id, root=root)
    known = _known(sorted({each.game for each in kept}), build_id, root)
    copies: dict[str, list[tuple[str, int]]] = defaultdict(list)
    for lot in collection.holdings(build_id, root=root):
        item, place = known.printings.get(
            lot.product_id or "", ("", "printing unknown")
        )
        copies[item].append(
            (place + (" foil" if lot.finish == "foil" else ""), lot.qty)
        )
    owned = {item: sum(qty for _place, qty in lots) for item, lots in copies.items()}

    using: dict[tuple[str, str], Using] = {}
    for each in kept:
        folder, name = _place(each.name)
        checked, problems, named = _checked(each, build_id, root)
        write(
            path / folder / f"{name}.md",
            pages.list_page(each, owned, checked, problems),
            done,
        )
        if named is not None:
            using.setdefault((each.game, named.format), Using(named)).lists.append(
                (name, each)
            )
    if using:
        _format_pages(path, using, build_id, root, done)

    if cards:
        faces: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for row in build.rows(build_id, "catalog", "faces", root=root):
            faces[row["item_id"]].append(row)
        prices = _prices(build_id, known.printings, root)
        for item, name in _linked(found, kept, known).items():
            game, card = known.cards[item]
            note = path / GENERATED / CARDS / f"{name}.md"
            shown = [
                pages.face(row)
                for row in sorted(faces[item], key=lambda row: row["face"])
            ]
            facts = [
                pages.price_line(prices.get(item), old(note)),
                pages.owned_line(copies.get(item, [])),
            ]
            write(note, pages.card_page(card.name, game, shown, facts), done)

    prune(found, done)
    return done
