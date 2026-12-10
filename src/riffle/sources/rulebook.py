"""Read a publisher's rules: its numbered sections, glossary, and when it takes effect.

Two forms are read. A plain-text file, the form Wizards publishes Magic's Comprehensive
Rules in, is read whole. A line that starts with a number in the document's own
numbering opens a section (``100.``, ``100.1.``, ``100.1a``, ``1.0.1``), and the lines
after it, up to the next such line, are its text. A numbered line whose words end
without a stop is the section's heading: ``702.9. Flying`` is a heading, ``100.1. These
rules apply...`` is text. A table of contents repeats the first headings, so the body
starts where the first numbered line is written for the last time. The glossary follows
the line ``Glossary``, one term a paragraph: the term on its first line, what it means
on the lines after, up to the line ``Credits``.

A PDF, the form the tournament documents come in, is read for its headings alone, from
its outline, which is how a reader of the file finds a part of it. Its text is laid out
for a page and is not read. A heading that starts with a number is that numbered
section; one that does not, such as ``Introduction``, is a section named by its heading.

When the document takes effect and which version it is are read from its words before
the body, or a PDF's first page. Each value is kept as the document writes it: what a
date or a version means, and which section a glossary term points at, are decided in
SQL.
"""

import re
from collections.abc import Iterable, Iterator
from io import BytesIO
from typing import Any

from pypdf import PdfReader
from pypdf.errors import PyPdfError

from riffle.common.errors import Unreadable

PDF = b"%PDF-"
TEXT, PAGES = "text", "pdf"
"""A document's forms: plain text read whole, and a PDF read for its headings."""
NUMBERED = re.compile(r"(?P<number>\d+(?:\.\d+)*[a-z]?)(?P<stop>\.?)\s+(?P<words>\S.*)")
STOPS = (".", ":", ";", "!", "?", ")", '"', "”")
"""What a line of text ends with and a heading does not."""
HEADING_MOST = 80
"""The longest a heading runs, in characters; a longer numbered line is text."""
GLOSSARY, CREDITS = "glossary", "credits"
DATE = r"[A-Za-z]+ \d{1,2}, \d{4}|\d{1,2} [A-Za-z]+ \d{4}|\d{4}-\d{2}-\d{2}"
EFFECTIVE = re.compile(
    rf"effective(?: as of| from| on)?:?\s+(?P<date>{DATE})", re.IGNORECASE
)
VERSION = re.compile(r"\bversion\s+(?P<version>\d+(?:\.\d+)*)", re.IGNORECASE)

Section = dict[str, Any]


def _numbered(line: str, loose: bool = False) -> tuple[str, str] | None:
    """Return a line's section number and its words, when it opens a section.

    In a document's text a number opens a section when it has a dot in it or after it,
    or ends in a letter, so that a line that starts with a count, such as ``2 or more
    players``, does not. A heading of an outline is never a sentence, so any number it
    starts with is loose.
    """
    found = NUMBERED.fullmatch(line)
    if found is not None and (
        loose
        or "." in found["number"]
        or found["stop"]
        or found["number"][-1].isalpha()
    ):
        return found["number"], found["words"]
    return None


def _heading(words: str) -> bool:
    """Say whether a numbered line's words are a heading and not a sentence of text."""
    return len(words) <= HEADING_MOST and not words.endswith(STOPS)


def _named(line: str, name: str) -> bool:
    return line.casefold() == name


def _said(words: str) -> dict[str, str | None]:
    """Return a document's stated effective day and version, as written."""
    effective, version = EFFECTIVE.search(words), VERSION.search(words)
    return {
        "effective": effective["date"] if effective else None,
        "version": version["version"] if version else None,
    }


def _sections(lines: Iterable[str]) -> list[Section]:
    """Return a document body's numbered sections, each with its text, in order.

    A number written twice keeps its first section, and the lines after the second are
    left out.
    """
    found: dict[str, Section] = {}
    current: Section | None = None
    for line in lines:
        opened = _numbered(line)
        if opened is not None:
            number, words = opened
            titled = _heading(words)
            current = None
            if number not in found:
                current = found[number] = {
                    "section": number,
                    "heading": words if titled else None,
                    "text": None if titled else words,
                    "position": len(found) + 1,
                }
        elif line and current is not None:
            current["text"] = f"{current['text']}\n{line}" if current["text"] else line
    return list(found.values())


def _terms(lines: list[str]) -> list[dict[str, str | None]]:
    """Return a glossary's terms, one a paragraph, each once, with what it means."""
    found: dict[str, dict[str, str | None]] = {}
    paragraph: list[str] = []
    for line in [*lines, ""]:
        if line:
            paragraph.append(line)
        elif paragraph:
            term, *meaning = paragraph
            found.setdefault(term, {"term": term, "text": "\n".join(meaning) or None})
            paragraph = []
    return list(found.values())


def text(body: bytes) -> dict[str, Any]:
    """Read a text document whole: sections, glossary, and what it says of itself."""
    lines = [
        line.strip() for line in body.decode("utf-8-sig", errors="replace").splitlines()
    ]
    first = next((line for line in lines if _numbered(line)), None)
    start = (
        len(lines) - 1 - lines[::-1].index(first) if first is not None else len(lines)
    )
    glossary = next(
        (at for at in range(start, len(lines)) if _named(lines[at], GLOSSARY)),
        len(lines),
    )
    credits = next(
        (at for at in range(glossary, len(lines)) if _named(lines[at], CREDITS)),
        len(lines),
    )
    return {
        "form": TEXT,
        **_said(" ".join(lines[:start] or lines)),
        "sections": _sections(lines[start:glossary]),
        "terms": _terms(lines[glossary + 1 : credits]),
    }


def _titles(outline: Iterable[Any]) -> Iterator[str]:
    """Return an outline's titles in the order a reader meets them.

    Each part's title comes before its own parts'.
    """
    for entry in outline:
        if isinstance(entry, list):
            yield from _titles(entry)
        else:
            yield str(entry.title).strip()


def headings(body: bytes) -> dict[str, Any]:
    """Read a PDF for its outline's headings and for what its first page says of it.

    Raises:
        PyPdfError: The file is not a PDF pypdf can open.
    """
    reader = PdfReader(BytesIO(body))
    found: dict[str, Section] = {}
    for title in _titles(reader.outline):
        opened = _numbered(title, loose=True)
        number, words = opened if opened is not None else (title, "")
        if title and number not in found:
            found[number] = {
                "section": number,
                "heading": words,
                "text": None,
                "position": len(found) + 1,
            }
    first = reader.pages[0].extract_text() if reader.pages else ""
    return {
        "form": PAGES,
        **_said(" ".join(first.split())),
        "sections": list(found.values()),
        "terms": [],
    }


def document(body: bytes, name: str) -> Section:
    """Return a rules document as its staging model reads it, in either form.

    Args:
        body: The document's bytes.
        name: What an error calls the document.

    Raises:
        Unreadable: The document is a PDF that does not open.
    """
    try:
        return headings(body) if body.startswith(PDF) else text(body)
    except (PyPdfError, ValueError) as e:
        raise Unreadable(name, f"does not open as a PDF ({e})") from e
