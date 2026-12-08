"""Read the Obsidian vault for the earlier commands: deck notes and buy lines.

A deck note is any .md under the notes folder's mtg/ whose front matter says game: mtg
and whose body holds a decklist in a fenced code block, preferably under a "Moxfield
import" heading (``riffle.common.markdown``, which the platform's lists read notes
through too). Nothing here writes; see export/obsidian.py. The platform's
``riffle.lists`` replaces this module once the earlier commands are retired.
"""

import os
from contextlib import suppress
from pathlib import Path

from riffle.common import markdown
from riffle.common.links import key
from riffle.config import HIDDEN_FOLDER
from riffle.ingest.local.decklist import parse_text
from riffle.models import Deck

Unreadable = list[tuple[Path, str]]
"""The notes that couldn't be read, each with why."""
PRECON = "precon:"


def read_deck(path: Path) -> Deck | None:
    """Read a deck note's deck; None for other notes or a stub with no list yet.

    Raises:
        OSError: The note cannot be read.
        UnicodeDecodeError: The note is not UTF-8.
    """
    text = path.read_text(encoding="utf-8")
    meta = markdown.front_matter(text)
    block = markdown.block(text) if meta.get("game") == "mtg" else None
    deck = parse_text(block, slug=path.stem) if block is not None else None
    if deck is None or not deck.entries:
        return None
    deck.meta = meta | {"path": str(path)}
    return deck


def deck_notes(mtg_dir: Path) -> list[Path]:
    """Return every note a deck may be in.

    A sync service's conflict copy isn't one (see conflicts).
    """
    return [note for note in markdown.notes(mtg_dir) if not markdown.is_conflict(note)]


def conflicts(mtg_dir: Path, hidden: str = HIDDEN_FOLDER) -> list[Path]:
    """Return conflict copies among deck notes and version logs, for a person to merge.

    The version logs are read in view and in the hidden folder. _generated/'s copies are
    rebuilt, and pruned with the rest of what a sync didn't write.
    """
    found = [note for note in markdown.notes(mtg_dir) if markdown.is_conflict(note)]
    for logs in (mtg_dir / "_log", mtg_dir / hidden / "_log"):
        if logs.is_dir():
            found += [p for p in logs.iterdir() if markdown.is_conflict(p)]
    return sorted(found)


def doubled_logs(mtg_dir: Path, hidden: str = HIDDEN_FOLDER) -> list[str]:
    """Return the logs in both mtg/_log/ and mtg/<hidden>/_log/, for a person to merge.

    A sync appends to the one beside its deck's list and leaves the other as it is.
    """

    def logs(folder: Path) -> set[str]:
        return {p.name for p in folder.glob("*-versions.md")}

    return sorted(logs(mtg_dir / "_log") & logs(mtg_dir / hidden / "_log"))


def linking(notes_dir: Path) -> list[Path]:
    """Return every note whose card links are a person's and in Obsidian's view.

    That is every note under the notes folder but Riffle's own (_generated/, _log/),
    sync-conflict copies, and those in a folder whose name starts with a dot, which
    Obsidian never indexes (the hidden folder's decks among them).
    """
    return [
        note
        for note in markdown.notes(notes_dir, markdown.OWN, dots=False)
        if not markdown.is_conflict(note)
    ]


def riffle_notes(mtg_dir: Path) -> list[Path]:
    """Return the notes Riffle writes that link cards.

    They are its tables in _generated/ (not the card notes, a folder below) and the
    version logs in _log/.
    """
    found: list[Path] = []
    for folder in (mtg_dir / "_generated", mtg_dir / "_log"):
        if folder.is_dir():
            found += sorted(
                p for p in folder.glob("*.md") if not markdown.is_conflict(p)
            )
    return found


def names(vault_dir: Path) -> dict[str, Path]:
    """Return every note in the vault by its name (riffle.common.links.key).

    Riffle's generated notes and those in hidden folders (.obsidian, .trash) are left
    out. Obsidian opens the note a link names, whatever folder it's in, so a card name
    one of these has gets no card note. The first note of a name, walking folders in
    order, stands.
    """
    found: dict[str, Path] = {}
    for folder, dirs, files in os.walk(vault_dir):
        dirs[:] = sorted(d for d in dirs if d != "_generated" and not d.startswith("."))
        for name in sorted(files):
            if name.endswith(".md"):
                found.setdefault(key(name[:-3]), Path(folder, name))
    return found


def decks(mtg_dir: Path, unreadable: Unreadable | None = None) -> list[Deck]:
    """Return every deck note's deck.

    A note that can't be read (not UTF-8, say) raises, unless unreadable is given: then
    it's skipped and listed there, so one note can't stop a sync.
    """
    found = []
    for p in deck_notes(mtg_dir):
        try:
            deck = read_deck(p)
        except (OSError, UnicodeDecodeError) as e:
            if unreadable is None:
                raise
            unreadable.append((p, markdown.why(e)))
        else:
            if deck:
                found.append(deck)
    return found


def _readable(mtg_dir: Path) -> list[tuple[Path, str]]:
    """Return every readable deck note with its text, passing over the rest."""
    found = []
    for p in deck_notes(mtg_dir):
        with suppress(OSError, UnicodeDecodeError):
            found.append((p, p.read_text(encoding="utf-8")))
    return found


def formats(mtg_dir: Path) -> set[str]:
    """Return the formats the deck notes are in, from their front matter alone.

    A deck's format is commander when it names none. A note that can't be read is passed
    over.
    """
    metas = [markdown.front_matter(text) for _path, text in _readable(mtg_dir)]
    return {
        str(meta.get("format", "commander")).lower()
        for meta in metas
        if meta.get("game") == "mtg"
    }


def precon_boxes(mtg_dir: Path) -> dict[str, list[Path]]:
    """Return each precon box the deck notes register, with the notes that do.

    A note's front matter says source: precon:<box> for a box you own
    (riffle.ingest.local.precons). A note that can't be read is passed over.
    """
    found: dict[str, list[Path]] = {}
    for p, text in _readable(mtg_dir):
        source = (
            str(markdown.front_matter(text).get("source", "")) if PRECON in text else ""
        )
        if source.startswith(PRECON) and (box := source.removeprefix(PRECON).strip()):
            found.setdefault(box, []).append(p)
    return found


def from_file(ref: str) -> Deck | None:
    """Return a deck by the path to its .md or .txt file, which needs no vault.

    None for a reference that isn't one.

    Raises:
        ValueError: The .md file holds no game: mtg front matter or no decklist block.
    """
    p = Path(ref).expanduser()
    if p.suffix == ".txt" and p.exists():
        return parse_text(p.read_text(encoding="utf-8-sig"), slug=p.stem)
    if p.suffix == ".md" and p.exists():
        deck = read_deck(p)
        if deck:
            return deck
        raise ValueError(f"{p} has no game: mtg frontmatter or no decklist block")
    return None


def find(mtg_dir: Path, ref: str) -> Deck:
    """Return a deck by slug ("krenko-goblins") or .md or .txt file path (from_file).

    Raises:
        LookupError: No deck note has that name.
    """
    found = from_file(ref)
    if found is not None:
        return found
    for note in deck_notes(mtg_dir):
        if note.stem == ref:
            deck = read_deck(note)
            if deck:
                return deck
    raise LookupError(f"no deck note named {ref!r} under {mtg_dir}")


def buy_cards(tcg_dir: Path, unreadable: Unreadable | None = None) -> list[str]:
    """Return the card names on every unticked #mtg/buy line in the vault, each once.

    A note that can't be read raises, or is skipped and listed in unreadable, as in
    decks().
    """
    return markdown.buy_lines(tcg_dir, "mtg", unreadable)
