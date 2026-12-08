"""A list written in the form another app imports.

    moxfield
        Commander, Companion, Deck, and Sideboard sections; "1 Name (SET) 123" when
        pinned
    manabox
        a line a card, "1 Name (SET) 123" when pinned
    arena
        Magic: The Gathering Arena's import: the same sections, names alone
    mtgo
        Magic Online's: the main deck, a blank line, then the sideboard, with the
        commander and companion in the sideboard, as Magic Online reads them
    tcgplayer
        a store's mass entry: only what is still to buy, a count and a name a line

A printing is pinned only where one is given for the item, such as a printing the owner
holds, or the list itself names one; otherwise an import chooses its own.
"""

from collections.abc import Callable, Mapping, Sequence

from riffle.lists.reading import Line
from riffle.lists.release import Release

FORMS = ("moxfield", "manabox", "mtgo", "arena", "tcgplayer")
SECTIONS = (
    ("commander", "Commander"),
    ("companion", "Companion"),
    ("main", "Deck"),
    ("sideboard", "Sideboard"),
)
SPLIT = frozenset({"split", "aftermath"})
"""The layouts of a card whose halves Magic Online names together, as ``Fire/Ice``."""

type Pins = Mapping[str, tuple[str, str]]
"""The printing to pin for an item, as its set code and collector number."""


def _pinned(line: Line, pins: Pins, products: Mapping[str, tuple[str, str]]) -> str:
    held = pins.get(line.item_id or "") or products.get(line.product_id or "")
    return (
        f"{line.count} {line.name} ({held[0].upper()}) {held[1]}"
        if held
        else f"{line.count} {line.name}"
    )


def _in(lines: Sequence[Line], section: str) -> list[Line]:
    return [line for line in lines if line.top == section]


def _sections(lines: Sequence[Line], write: Callable[[Line], str]) -> list[str]:
    out: list[str] = []
    for section, header in SECTIONS:
        held = _in(lines, section)
        if held:
            out += [header, *(write(line) for line in held), ""]
    return out


def _mtgo_name(line: Line) -> str:
    """Return a card's Magic Online name: split halves joined, else the front's."""
    if " // " not in line.name:
        return line.name
    layout = (line.card.extra.get("layout") if line.card else None) or ""
    return (
        line.name.replace(" // ", "/")
        if layout in SPLIT
        else line.name.split(" // ")[0]
    )


def write(
    lines: Sequence[Line],
    form: str,
    *,
    release: Release | None = None,
    pins: Pins | None = None,
    missing: Mapping[str, int] | None = None,
) -> str:
    """Write a list's lines in an app's form.

    Args:
        lines: The list's lines.
        form: One of ``FORMS``.
        pins: The printing to pin for each item, by item.
        release: The release the list was resolved against, which says which printing a
            line names.
        missing: For ``tcgplayer``, how many of each line's item are still to buy, by
            name.

    Raises:
        ValueError: The form is not one of ``FORMS``.
    """
    pins = pins or {}
    products = (
        {
            each.product_id: (each.set_code, each.collector_number)
            for each in release.products
        }
        if release
        else {}
    )
    if form == "tcgplayer":
        out = [
            f"{count} {name}" for name, count in (missing or {}).items() if count > 0
        ]
    elif form == "moxfield":
        out = _sections(lines, lambda line: _pinned(line, pins, products))
    elif form == "arena":
        out = _sections(lines, lambda line: f"{line.count} {line.name}")
    elif form == "manabox":
        ordered = [
            line for section, _header in SECTIONS for line in _in(lines, section)
        ]
        out = [_pinned(line, pins, products) for line in ordered]
    elif form == "mtgo":
        main = [f"{line.count} {_mtgo_name(line)}" for line in _in(lines, "main")]
        side = [
            f"{line.count} {_mtgo_name(line)}"
            for section in ("commander", "companion", "sideboard")
            for line in _in(lines, section)
        ]
        out = main + (["", *side] if side else [])
    else:
        raise ValueError(f"no form {form!r}; the forms are {', '.join(FORMS)}")
    return "\n".join(out).rstrip("\n") + "\n"
