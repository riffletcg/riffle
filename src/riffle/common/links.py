"""How a note links a card or a page: the one place the link form lives.

A card links by its safe name, the front face without the characters a file name cannot
hold, and shows its own name: [[Fire|Fire // Ice]], [[Summon Bahamut|Summon: Bahamut]].
A name that is already safe links plainly, [[Sol Ring]]. The safe name is also the name
of the card's note, so every link opens it. In a table the bar is escaped.

The notes Riffle writes (``riffle.notes``) and the earlier vault export
(``riffle.export``) both link this way, and the catalog finds a card by its safe name.
"""

import re
import unicodedata

# What a note's file name cannot hold: the union of what macOS, Linux, Windows,
# Obsidian, and the sync services refuse, so one folder of notes works on every machine.
UNSAFE = re.compile(r'[\\/:*?"<>|]')
# A link's target, and what it shows when it carries a name; a table escapes the bar.
LINK = re.compile(r"\[\[([^\]|#\\]+)\\?(?:[|#][^\]]*)?\]\]")


def safe_name(name: str) -> str:
    """Return a name as a note can be named.

    Keep the front face, drop unsafe characters, and collapse spaces.
    """
    return " ".join(UNSAFE.sub("", name.split(" // ")[0]).split())


def link(name: str, *, table: bool = False) -> str:
    """Return the link to a card or a page, shown under its own name.

    In a table the bar is escaped.
    """
    target = safe_name(name)
    if target == name:
        return f"[[{name}]]"
    bar = "\\|" if table else "|"
    return f"[[{target}{bar}{name}]]"


def written(target: str) -> str:
    """Return a link to a target as a note wrote it, to name the link in a message."""
    return f"[[{target}]]"


def key(name: str) -> str:
    """Return a note's name as macOS and Obsidian compare it: composed, casefolded."""
    return unicodedata.normalize("NFC", name).casefold()


def targets(text: str) -> list[str]:
    """Return every link target in a note's text, its accents composed."""
    return [unicodedata.normalize("NFC", each.strip()) for each in LINK.findall(text)]
