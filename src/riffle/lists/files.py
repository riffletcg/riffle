"""The owner's list files: a ``.txt`` of list text, or a Markdown note that holds one.

A note is a list when its front matter names the game and its body holds the list in a
fenced block, the block under a heading that says ``import`` or else the first block whose
lines are mostly counts and names. A note whose block holds nothing yet is a stub, not a
list. Riffle's own folders (``_generated``, ``_log``) and the folders of notes about a list
rather than lists (``archetypes``, ``matchups``) are never entered, and a copy a sync service
made of a note changed in two places at once is told by its name and never read.

Nothing here writes a file.
"""

import os
import re
from collections.abc import Iterator, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.common.errors import RiffleError

MAGIC = "mtg"
OWN = frozenset({"_generated", "_log"})
"""The folders Riffle writes, which are never read for a list or a buy line."""
SKIPPED = OWN | {"archetypes", "matchups"}
FENCE = re.compile(r"^```[^\n]*\n(.*?)^```", re.M | re.S)
IMPORT = re.compile(r"^#+ .*\bimport\b.*$", re.M | re.I)
CARD_LINE = re.compile(r"^\s*\d+x?\s+\S")
MOSTLY = 0.6
"""The share of a block's lines that must be counts and names for it to be taken as a list."""
BUY_LINE = re.compile(r"^\s*- \[ \] .*?\[\[([^\]|#]+)(?:[|#][^\]]*)?\]\].*#(\w+)/buy\b", re.M)
# The copy a sync service keeps when a file changed in two places at once: pCloud's
# "note [conflicted 2].md", Dropbox's and Nextcloud's "note (… conflicted copy …).md", and
# Syncthing's "note.sync-conflict-20261002-061151-ABCDEFG.md". A card named "Zuko,
# Conflicted" is not one.
CONFLICT = re.compile(
    r" \[conflicted(?: \d+)?\]\.md$|\(.*conflicted copy.*\)\.md$|\.sync-conflict-\d{8}-\d{6}-\w+\.md$", re.I
)


class NotAList(RiffleError):
    """A file named as a list holds none."""


@dataclass(frozen=True)
class Listed:
    """A list as its file holds it.

    Attributes:
        path: The file.
        game: The game, from the note's front matter, or as given for a ``.txt``.
        text: The list text.
        format: The format the note names; none when it names none.
        meta: The note's front matter.
    """

    path: Path
    game: str
    text: str
    format: str | None = None
    meta: Mapping[str, Any] = field(default_factory=dict)

    @property
    def name(self) -> str:
        """Return the list's name: its file's, without the suffix."""
        return self.path.stem


@dataclass
class Found:
    """The lists of a folder, and the files that could not be read, each with why."""

    lists: list[Listed] = field(default_factory=list)
    unreadable: list[tuple[Path, str]] = field(default_factory=list)


def front_matter(text: str) -> dict[str, Any]:
    """Read the small part of YAML notes use: plain values, ``[a, b]`` lists, and ``- item`` lists."""
    end = text.find("\n---", 3) if text.startswith("---") else -1
    found: dict[str, Any] = {}
    key = None
    for line in text[3:end].splitlines() if end >= 0 else ():
        item = line.strip()
        if item.startswith("- ") and key is not None and isinstance(found.get(key), list):
            found[key].append(item[2:].strip().strip("\"'"))
        elif ":" in line and not line.startswith((" ", "\t")):
            name, _colon, value = line.partition(":")
            key, value = name.strip(), value.strip()
            if " #" in value and not value.startswith(("'", '"')):
                value = value.split(" #", 1)[0].strip()
            if value.startswith("[") and value.endswith("]"):
                found[key] = [each.strip().strip("\"'") for each in value[1:-1].split(",") if each.strip()]
            else:
                found[key] = value.strip("\"'") if value else []
    return found


def block(text: str) -> str | None:
    """Return a note's list: the fenced block under an import heading, else the first that is mostly cards."""
    heading = IMPORT.search(text)
    under = FENCE.search(text, heading.end()) if heading else None
    if under:
        return under.group(1)
    for fenced in FENCE.finditer(text):
        held = [line for line in fenced.group(1).splitlines() if line.strip()]
        if held and sum(bool(CARD_LINE.match(line)) for line in held) >= len(held) * MOSTLY:
            return fenced.group(1)
    return None


def is_conflict(path: Path) -> bool:
    """Say whether a sync service made this file as a conflict copy."""
    return CONFLICT.search(path.name) is not None


def notes(folder: Path, skip: frozenset[str] = SKIPPED, *, dots: bool = True) -> Iterator[Path]:
    """Yield every Markdown note under a folder, sorted, never entering a skipped folder.

    Args:
        folder: Where to look.
        skip: Folders never entered, by name.
        dots: Whether to enter a folder whose name starts with a dot.
    """
    found = []
    for at, folders, names in os.walk(folder):
        folders[:] = [name for name in folders if name not in skip and (dots or not name.startswith("."))]
        found += [Path(at, name) for name in names if name.endswith(".md")]
    yield from sorted(found)


def from_note(path: Path) -> Listed | None:
    """Read a note's list; None when the note is not a list or is a stub."""
    text = path.read_text(encoding="utf-8")
    meta = front_matter(text)
    held = block(text) if meta.get("game") else None
    if held is None or not any(CARD_LINE.match(line) for line in held.splitlines()):
        return None
    named = meta.get("format")
    return Listed(path, str(meta["game"]), held, str(named).lower() if named else None, meta)


def from_file(path: Path, game: str = MAGIC) -> Listed:
    """Read a list from its file: a ``.md`` note, or a ``.txt`` of list text of the game given.

    Raises:
        NotAList: The file is a note that holds no list, or neither kind of file.
        OSError: The file cannot be read.
        UnicodeDecodeError: The file is not UTF-8.
    """
    path = path.expanduser()
    if path.suffix == ".txt":
        return Listed(path, game, path.read_text(encoding="utf-8-sig"))
    found = from_note(path) if path.suffix == ".md" else None
    if found is None:
        raise NotAList(f"{path} holds no list: a note names its game in its front matter and fences its list")
    return found


def _why(e: OSError | UnicodeDecodeError) -> str:
    return "not UTF-8" if isinstance(e, UnicodeDecodeError) else e.strerror or str(e)


def folder(path: Path) -> Found:
    """Read every list under a folder; a note that cannot be read is named, and the rest are read."""
    found = Found()
    for note in notes(path):
        if not is_conflict(note):
            try:
                listed = from_note(note)
            except (OSError, UnicodeDecodeError) as e:
                found.unreadable.append((note, _why(e)))
            else:
                if listed is not None:
                    found.lists.append(listed)
    return found


def find(path: Path, name: str) -> Listed:
    """Find a list by the path to its file, or by its name under a folder.

    Raises:
        LookupError: No list under the folder has that name.
    """
    given = Path(name).expanduser()
    if given.suffix in (".md", ".txt") and given.exists():
        return from_file(given)
    for each in folder(path).lists:
        if each.name == name:
            return each
    raise LookupError(f"no list named {name!r} under {path}")


def buy_lines(path: Path, game: str = MAGIC) -> list[str]:
    """Return the items named on every unticked buy line of a game under a folder, each once, in order.

    A buy line is a task not yet done, ``- [ ]``, that links an item and is tagged ``#<game>/buy``.
    """
    seen: dict[str, None] = {}
    for note in notes(path, OWN):
        if not is_conflict(note):
            for found in BUY_LINE.finditer(note.read_text(encoding="utf-8")):
                if found.group(2) == game:
                    seen.setdefault(found.group(1).strip(), None)
    return list(seen)
