"""The owner's notes as files: front matter, the fenced list, buy lines, and the walk.

A note opens with front matter between ``---`` lines, in the small part of YAML notes
use. Its list is the fenced block under a heading that says ``import``, or else the
first block whose lines are mostly counts and names. A buy line is a task not yet done,
``- [ ]``, that links an item and is tagged ``#<game>/buy``. Riffle's own folders
(``_generated``, ``_log``) hold nothing a person wrote, and a copy a sync service made
of a note changed in two places at once is told by its name and never read.

The lists (``riffle.lists``), the notes Riffle writes (``riffle.notes``), and the
earlier vault reader (``riffle.vault``) all read notes this way. Nothing here writes a
file.
"""

import os
import re
from collections.abc import Iterator
from decimal import Decimal
from pathlib import Path
from typing import Any

OWN = frozenset({"_generated", "_log"})
"""The folders Riffle writes, which are never read for a list or a buy line."""
SKIPPED = OWN | {"archetypes", "matchups"}
"""The folders never entered for a list: Riffle's own and those of notes about lists."""
FENCE = re.compile(r"^```[^\n]*\n(.*?)^```", re.MULTILINE | re.DOTALL)
IMPORT = re.compile(r"^#+ .*\bimport\b.*$", re.MULTILINE | re.IGNORECASE)
CARD_LINE = re.compile(r"^\s*\d+x?\s+\S")
MOSTLY = 0.6
"""The share of a block's lines that must be counts and names for it to be a list."""
BUY_LINE = re.compile(
    r"^\s*- \[ \] .*?\[\[([^\]|#]+)(?:[|#][^\]]*)?\]\].*#(\w+)/buy\b", re.MULTILINE
)
PRICE = re.compile(r"^Price on (\d{4}-\d{2}-\d{2}): (.*)$", re.MULTILINE)
# The copy a sync service keeps when a file changed in two places at once: pCloud's
# "note [conflicted 2].md", Dropbox's and Nextcloud's "note (… conflicted copy …).md",
# and Syncthing's "note.sync-conflict-20261002-061151-ABCDEFG.md". A card named "Zuko,
# Conflicted" is not one.
CONFLICT = re.compile(
    r" \[conflicted(?: \d+)?\]\.md$|\(.*conflicted "
    r"copy.*\)\.md$|\.sync-conflict-\d{8}-\d{6}-\w+\.md$",
    re.IGNORECASE,
)


def front_matter(text: str) -> dict[str, Any]:
    """Read the small part of YAML notes use.

    That is plain values, ``[a, b]`` lists, and ``- item`` lists.
    """
    end = text.find("\n---", 3) if text.startswith("---") else -1
    found: dict[str, Any] = {}
    key = None
    for line in text[3:end].splitlines() if end >= 0 else ():
        item = line.strip()
        if (
            item.startswith("- ")
            and key is not None
            and isinstance(found.get(key), list)
        ):
            found[key].append(item[2:].strip().strip("\"'"))
        elif ":" in line and not line.startswith((" ", "\t")):
            name, _colon, value = line.partition(":")
            key, value = name.strip(), value.strip()
            if " #" in value and not value.startswith(("'", '"')):
                value = value.split(" #", 1)[0].strip()
            if value.startswith("[") and value.endswith("]"):
                found[key] = [
                    each.strip().strip("\"'")
                    for each in value[1:-1].split(",")
                    if each.strip()
                ]
            else:
                found[key] = value.strip("\"'") if value else []
    return found


def block(text: str) -> str | None:
    """Return a note's list: the fenced block under an import heading.

    Else return the first fenced block that is mostly cards.
    """
    heading = IMPORT.search(text)
    under = FENCE.search(text, heading.end()) if heading else None
    if under:
        return under.group(1)
    for fenced in FENCE.finditer(text):
        held = [line for line in fenced.group(1).splitlines() if line.strip()]
        if (
            held
            and sum(bool(CARD_LINE.match(line)) for line in held) >= len(held) * MOSTLY
        ):
            return fenced.group(1)
    return None


def price_line(
    day: str,
    usd: float | Decimal | None,
    tix: float | Decimal | None,
    whose: str,
    old: str | None,
) -> str:
    """Say a card's price on a day, and whose price it is.

    It is in dollars on paper and in tix on MTGO.

    The day stays the one the note already gives while the price says the same, so a
    note is rewritten only when its price moves by a cent.

    Args:
        day: The day priced.
        usd: The paper price; none when there is none.
        tix: The MTGO price; none when the card is not on MTGO.
        whose: Whose price, and of which printing.
        old: The note as it is, if there is one.
    """
    paper = f"${usd:,.2f} paper" if usd is not None else "no paper price"
    online = f"{tix:,.2f} tix" if tix is not None else "not on MTGO"
    said = f"{paper}, {online} ({whose})."
    was = PRICE.search(old or "")
    return f"Price on {was.group(1) if was and was.group(2) == said else day}: {said}"


def is_conflict(path: Path) -> bool:
    """Say whether a sync service made this file as a conflict copy."""
    return CONFLICT.search(path.name) is not None


def notes(
    folder: Path, skip: frozenset[str] = SKIPPED, *, dots: bool = True
) -> Iterator[Path]:
    """Yield each Markdown note under a folder, sorted, never entering a skipped folder.

    A skipped folder is never walked into, so the thousands of notes Riffle generates
    cost nothing.

    Args:
        folder: Where to look.
        skip: Folders never entered, by name.
        dots: Whether to enter a folder whose name starts with a dot.
    """
    found = []
    for at, folders, names in os.walk(folder):
        folders[:] = [
            name
            for name in folders
            if name not in skip and (dots or not name.startswith("."))
        ]
        found += [Path(at, name) for name in names if name.endswith(".md")]
    yield from sorted(found)


def why(e: OSError | UnicodeDecodeError) -> str:
    """Say why a note could not be read: not UTF-8, or the system's reason."""
    return "not UTF-8" if isinstance(e, UnicodeDecodeError) else e.strerror or str(e)


def buy_lines(
    path: Path, game: str, unreadable: list[tuple[Path, str]] | None = None
) -> list[str]:
    """Return the items named on every unticked buy line of a game under a folder.

    Each item comes once, in order.

    Args:
        path: The folder.
        game: The game whose tag counts.
        unreadable: Where a note that cannot be read is listed, with why; without it,
            such a note raises.

    Raises:
        OSError: A note cannot be read, and no list for it was given.
        UnicodeDecodeError: A note is not UTF-8, and no list for it was given.
    """
    seen: dict[str, None] = {}
    for note in notes(path, OWN):
        if not is_conflict(note):
            try:
                text = note.read_text(encoding="utf-8")
            except (OSError, UnicodeDecodeError) as e:
                if unreadable is None:
                    raise
                unreadable.append((note, why(e)))
            else:
                for found in BUY_LINE.finditer(text):
                    if found.group(2) == game:
                        seen.setdefault(found.group(1).strip(), None)
    return list(seen)
