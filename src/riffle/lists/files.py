"""The owner's list files: a ``.txt`` of list text, or a Markdown note that holds one.

A note is a list when its front matter names the game and its body holds the list in a
fenced block (``riffle.common.markdown``). A note whose block holds nothing yet is a
stub, not a list. Riffle's own folders (``_generated``, ``_log``) and the folders of
notes about a list rather than lists (``archetypes``, ``matchups``) are never entered,
and a copy a sync service made of a note changed in two places at once is told by its
name and never read.

Nothing here writes a file.
"""

from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.common import markdown
from riffle.common.errors import RiffleError

MAGIC = "mtg"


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
    """A folder's lists, and its unreadable files, each with markdown.why."""

    lists: list[Listed] = field(default_factory=list)
    unreadable: list[tuple[Path, str]] = field(default_factory=list)


def from_note(path: Path) -> Listed | None:
    """Read a note's list; None when the note is not a list or is a stub."""
    text = path.read_text(encoding="utf-8")
    meta = markdown.front_matter(text)
    held = markdown.block(text) if meta.get("game") else None
    if held is None or not any(
        markdown.CARD_LINE.match(line) for line in held.splitlines()
    ):
        return None
    named = meta.get("format")
    return Listed(
        path, str(meta["game"]), held, str(named).lower() if named else None, meta
    )


def from_file(path: Path, game: str = MAGIC) -> Listed:
    """Read a list from a ``.md`` note, or a ``.txt`` of list text of the game given.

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
        raise NotAList(
            f"{path} holds no list: a note names its game in its front matter and "
            "fences its list"
        )
    return found


def folder(path: Path) -> Found:
    """Read every list under a folder, naming any note that cannot be read."""
    found = Found()
    for note in markdown.notes(path):
        if not markdown.is_conflict(note):
            try:
                listed = from_note(note)
            except (OSError, UnicodeDecodeError) as e:
                found.unreadable.append((note, markdown.why(e)))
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
    """Return the items named on every unticked buy line of a game under a folder.

    Each comes once, in order.

    A buy line is a task not yet done, ``- [ ]``, that links an item and is tagged
    ``#<game>/buy``.
    """
    return markdown.buy_lines(path, game)
