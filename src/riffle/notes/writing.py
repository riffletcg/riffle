"""The write contract: what Riffle may write in a folder of notes, and how.

A note a person wrote is read and never written. Riffle writes only its own folders,
``_generated`` and ``_log``, and there a note is written whole or not at all, and only
when what it says has changed, so a sync service uploads nothing on a day nothing moved.
A note Riffle no longer makes is pruned, but never a README. A sync service's conflict
copy is named and never read or removed, and a note that is not UTF-8 is skipped and
named.
"""

import os
from dataclasses import dataclass, field
from pathlib import Path

from riffle.common.errors import RiffleError
from riffle.common.files import atomic_write
from riffle.common.links import key
from riffle.common.markdown import OWN, is_conflict

GENERATED = "_generated"
README = "README.md"
CONFLICT = "a conflict copy"
NOT_UTF8 = "not UTF-8"


class NotWritten(RiffleError):
    """A note could not be written; the note as it was is left in place."""


@dataclass
class Exported:
    """What an export did to the notes.

    Attributes:
        written: The notes written, because they were new, missing, or said something
            else.
        unchanged: The notes left alone, because they already said the same.
        pruned: The notes removed, because nothing makes them any more.
        unread: The notes that could not be read, each with why.
    """

    written: list[Path] = field(default_factory=list)
    unchanged: list[Path] = field(default_factory=list)
    pruned: list[Path] = field(default_factory=list)
    unread: list[tuple[Path, str]] = field(default_factory=list)


@dataclass
class Folder:
    """A folder of notes as an export finds it.

    Attributes:
        people: The text of each note a person wrote that is in view, outside any dot
            folder.
        riffle: Every note in Riffle's own folders, which an export may rewrite or
            prune.
    """

    people: dict[Path, str] = field(default_factory=dict)
    riffle: list[Path] = field(default_factory=list)


def read(path: Path, done: Exported) -> Folder:
    """Read a folder of notes, naming each conflict copy and each note not in UTF-8."""
    found = Folder()
    for at, folders, names in os.walk(path):
        folders.sort()
        parts = Path(at).relative_to(path).parts
        for name in sorted(each for each in names if each.endswith(".md")):
            note = Path(at, name)
            if is_conflict(note):
                done.unread.append((note, CONFLICT))
            elif OWN & set(parts):
                found.riffle.append(note)
            elif not any(part.startswith(".") for part in parts):
                try:
                    found.people[note] = note.read_text(encoding="utf-8")
                except UnicodeDecodeError:
                    done.unread.append((note, NOT_UTF8))
    return found


def old(path: Path) -> str | None:
    """Return what a note of Riffle's says now; None when it is missing or not UTF-8."""
    try:
        return path.read_text(encoding="utf-8")
    except (FileNotFoundError, UnicodeDecodeError):
        return None


def write(path: Path, text: str, done: Exported) -> None:
    """Write a note of Riffle's whole, and only when it says something else.

    Raises:
        NotWritten: The note could not be written.
    """
    if GENERATED not in path.parts:
        raise NotWritten(f"{path} is outside Riffle's folders")
    if old(path) == text:
        done.unchanged.append(path)
        return
    try:
        atomic_write(path, text)
    except OSError as e:
        raise NotWritten(f"{path} could not be written: {e.strerror or e}") from e
    done.written.append(path)


def prune(found: Folder, done: Exported) -> None:
    """Remove each note of Riffle's this export did not make, but a README.

    Then remove any folder left empty.
    """
    made = {key(str(each)) for each in done.written + done.unchanged}
    for note in found.riffle:
        if (
            GENERATED in note.parts
            and note.name != README
            and key(str(note)) not in made
        ):
            note.unlink()
            done.pruned.append(note)
            folder = note.parent
            while GENERATED in folder.parts and not any(folder.iterdir()):
                folder.rmdir()
                folder = folder.parent
