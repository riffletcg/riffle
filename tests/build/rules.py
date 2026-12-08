"""Two publishers' made-up rules documents on two days, hand-written in their shapes.

Every word is invented for the tests; none is any game's rules text. Magic's
comprehensive rules come as plain text, the way Wizards publishes them: a title, the day
they take effect, a table of contents that repeats the first headings, numbered sections
with subrules and an example, a glossary, and credits. Its tournament rules and Flesh
and Blood's comprehensive rules come as PDFs, read for the headings of their outlines
and their first page. One section of Magic's is among those that define keywords. On the
second day Magic's comprehensive rules are published again, taking effect later, with
one rule reworded and one added.
"""

import shutil
from datetime import UTC, datetime, timedelta
from pathlib import Path

from tests.build import catalog

FIRST = datetime(2026, 12, 1, 8, 0, tzinfo=UTC)
SECOND = FIRST + timedelta(days=1)
STORE = Path(__file__).parents[1] / "fixtures" / "captures" / "rules"
"""The two days as a capture store kept in the repository.

``python -m tests.build.rules`` makes it again."""
WIZARDS = "https://media.wizards.com/2026/downloads"
LEGEND = "https://fabtcg.com/documents"

Outline = list[tuple[str, "Outline"]]


def _string(words: str) -> bytes:
    """Write words as a PDF string, its brackets and backslashes escaped."""
    return (
        b"("
        + words.replace("\\", "\\\\")
        .replace("(", "\\(")
        .replace(")", "\\)")
        .encode("latin-1")
        + b")"
    )


def pdf(page: str, outline: Outline) -> bytes:
    """Write a PDF by hand: one page saying the words given, and an outline of headings.

    Args:
        page: The words of the first and only page.
        outline: Each heading with the headings under it.
    """
    content = b"BT /F1 12 Tf 72 720 Td " + _string(page) + b" Tj ET"
    objects: list[bytes] = [
        b"<< /Type /Catalog /Pages 2 0 R /Outlines 3 0 R /PageMode /UseOutlines >>",
        b"<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
        b"",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
        b"/Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        b"<< /Length %d >>\nstream\n" % len(content) + content + b"\nendstream",
    ]

    def items(entries: Outline, parent: int) -> tuple[int, int, int]:
        """Write a level of the outline under its parent.

        Return its first and last items and their count.
        """
        numbers = [len(objects) + 1 + at for at in range(len(entries))]
        objects.extend(b"" for _v in entries)
        count = len(entries)
        for at, (title, below) in enumerate(entries):
            said = (
                b"<< /Title "
                + _string(title)
                + b" /Parent %d 0 R /Dest [4 0 R /XYZ 0 792 0]" % parent
            )
            if at:
                said += b" /Prev %d 0 R" % numbers[at - 1]
            if at + 1 < len(entries):
                said += b" /Next %d 0 R" % numbers[at + 1]
            if below:
                first, last, under = items(below, numbers[at])
                said += b" /First %d 0 R /Last %d 0 R /Count %d" % (first, last, under)
                count += under
            objects[numbers[at] - 1] = said + b" >>"
        return numbers[0], numbers[-1], count

    first, last, count = items(outline, 3)
    objects[2] = b"<< /Type /Outlines /First %d 0 R /Last %d 0 R /Count %d >>" % (
        first,
        last,
        count,
    )
    written = b"%PDF-1.7\n"
    offsets = []
    for number, said in enumerate(objects, start=1):
        offsets.append(len(written))
        written += b"%d 0 obj\n" % number + said + b"\nendobj\n"
    table = b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    table += b"".join(b"%010d 00000 n \n" % offset for offset in offsets)
    trailer = b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (
        len(objects) + 1,
        len(written),
    )
    return written + table + trailer


def comprehensive(day: datetime) -> bytes:
    """Write Magic's made-up comprehensive rules as of a day, in plain text."""
    second = day >= SECOND
    effective = "December 12, 2026" if second else "November 14, 2026"
    teapot = (
        "101.1. A teapot on the table is a permanent with no colour and a lid."
        if second
        else "101.1. A teapot on the table is a permanent with no colour."
    )
    lines = [
        "﻿Magic: The Gathering Comprehensive Rules",
        "",
        f"These rules are effective as of {effective}.",
        "",
        "Introduction",
        "",
        "A made-up introduction for the tests.",
        "",
        "Contents",
        "",
        "1. Game Concepts",
        "100. General",
        "101. Teapots",
        "2. Parts of a Turn",
        "200. Tea Breaks",
        "7. Additional Rules",
        "702. Keyword Abilities",
        "Glossary",
        "Credits",
        "",
        "1. Game Concepts",
        "",
        "100. General",
        "",
        "100.1. These made-up rules apply to any game with 2 or more players.",
        "",
        "100.1a A two-player game is a made-up game that begins with only two players.",
        "",
        "101. Teapots",
        "",
        teapot,
        "Example: A made-up player puts a teapot on the table. It has no colour.",
        "",
        "101.2. Pay {T} to draw a biscuit.",
        "",
        *(["101.3. A teapot may be refilled once each turn.", ""] if second else []),
        "2. Parts of a Turn",
        "",
        "200. Tea Breaks",
        "",
        "200.1. A tea break is a made-up step of each turn.",
        "",
        "7. Additional Rules",
        "",
        "702. Keyword Abilities",
        "",
        "702.1. Steeping",
        "",
        "702.1a Steeping is a made-up keyword ability.",
        "",
        "Glossary",
        "",
        "Biscuit",
        "A made-up object a player draws. See rule 101.2.",
        "",
        "Teapots",
        "A made-up kind of permanent.",
        "",
        "Kettle",
        "A made-up thing no rule names.",
        "",
        "Steeping",
        "A made-up keyword ability. See rule 702.1.",
        "",
        "Credits",
        "",
        "Made-up credits for the tests.",
        "",
    ]
    return "\r\n".join(lines).encode()


def tournament() -> bytes:
    """Write Magic's made-up tournament rules as a PDF with an outline."""
    return pdf(
        "Magic: The Gathering Tournament Rules Effective November 18, 2026",
        [
            ("Introduction", []),
            ("1. Arriving", [("1.1 Late arrivals", []), ("1.2 Tea breaks", [])]),
            ("2. Leaving", [("2.1 Early departures", [])]),
        ],
    )


def legend() -> bytes:
    """Write Flesh and Blood's made-up comprehensive rules as a PDF with an outline.

    The rules are numbered Flesh and Blood's own way.
    """
    return pdf(
        "Comprehensive Rules Version 2.4.0 Effective October 10, 2026",
        [("1 Kettles", [("1.0 General", [("1.0.1 Boiling", [])])]), ("2 Saucers", [])],
    )


def captures() -> list[tuple[str, str, str, bytes, datetime]]:
    """Return each capture of the two days: source, feed, address, body, and stamp."""
    rules = "documents/comprehensive-rules"
    return [
        (
            "wizards",
            rules,
            f"{WIZARDS}/MagicCompRules%2020261114.txt",
            comprehensive(FIRST),
            FIRST,
        ),
        (
            "wizards",
            rules,
            f"{WIZARDS}/MagicCompRules%2020261212.txt",
            comprehensive(SECOND),
            SECOND,
        ),
        (
            "wizards",
            "documents/tournament-rules",
            f"{WIZARDS}/MTG_MTR_2026_Nov18_EN.pdf",
            tournament(),
            FIRST,
        ),
        (
            "legendstory",
            rules,
            f"{LEGEND}/fab-comprehensive-rules-v2.4.0.pdf",
            legend(),
            FIRST,
        ),
    ]


if __name__ == "__main__":
    shutil.rmtree(STORE, ignore_errors=True)
    catalog.store(STORE, captures())
